# 61. Engineering Detail: `gift-core-axioms` — Bit-Exact `I256` Financial Kernels, `0x08 EuclidScale`, DST-Safe Civil Recurrence & Unicode 16.0.0 / Zero-ReDoS `StaticDfa`

> **Document ID:** `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md`  
> **Milestone:** 38 (Pure Design Only — Zero Rust Implementation)  
> **Status:** Normative Engineering Specification (Single-Source Semantic Kernel Contract)  
> **Applies To:** `gift-core-axioms` (`#![no_std]`, `#![forbid(unsafe_code)]`, `#![deny(clippy::arithmetic_side_effects)]`) shared identically by:  
> 1. **Path A — AOT `Rust-0` (`core_m0` / `dist_m2` / `host_rt`)** (Docs `47_`, `49_`, `50_`)  
> 2. **Path C — `gift-vm` (`GFVM1` 4-Role Bytecode VM)** (Doc `53_`, Lock `GFVM-3`)  
> 3. **Wall 2 — `gift-verifier` (`GFC1 v2` Proof Kernel)** (Docs `40_`, `42_`, `{syn, sha2}` TCB)  
> **Authoritative Precedence:** `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L01–L25), Doc `40_` (Flow-SMT & `0x08 EuclidScale`), Doc `44_` (105-Code Diagnostic Constitution), Doc `52_` (Unified 30-Module `std.*`), Doc `53_` (`GFVM1` Parity Audit).

---

## Executive Summary & Architectural Invariants

To guarantee **bit-exact cross-backend semantic equivalence** (`BLAKE3(GFCBOR1(StepDecision, State'))` identity across `Rust-0`/LLVM, `Rust-0`/Cranelift, `gift-vm`, and future `Wasm32`/`C23` targets) with **zero Wall 2 TCB bloat**, Gift v1.0 factors all arithmetic, civil-time, Unicode security, and regular-language kernels into a single pure-design specification implemented in **`gift-core-axioms::kernels`**.

Every algorithm in this document obeys six immutable **Class 1 Hard Laws**:

1. **Zero `unsafe` & Zero Undefined Behavior:** Every bit manipulation, limb carry/borrow, table index, and state transition is specified using total or explicitly checked operations (`overflowing_add`, `overflowing_sub`, `widening_mul` via `u128`, bounds-checked indexing). No raw pointers, no inline assembly, no `unchecked_*` intrinsics.
2. **Zero Floating-Point Instructions:** IEEE-754 `f32`/`f64` instructions are forbidden across all financial, civil-time, Unicode, and DFA kernels. Every computation is exact integer or exact rational-over-`I256` arithmetic.
3. **Zero Heap Allocation in Zone A Kernels:** All `I256`, `Decimal<S>`, `EuclidScale`, `CivilDateTime`, UTF-8 validation, Stream-Safe combining-mark validation, and `StaticDfa` kernels execute strictly in $O(1)$ stack space (`<= 512 B` per kernel frame, comfortably inside the `16 KiB` Zone A `core_m0` stack budget proven by Pass 4.6).
4. **Endianness & Architecture Independence:** Internal limb arrays use explicit little-endian limb ordering (`limbs[0]` = least significant 64 bits); all wire encodings (`GFC1 v2`, `GFPLG1`, `GFCBOR1`, `BLAKE3` domain inputs) use explicit little-endian or big-endian byte conversions specified bit-for-bit below.
5. **Class 1 vs. Class 2 Separation (Constitution Law L09):** Mathematical bit-widths (`I256` = 256 bits, `Decimal<S>` scale $S \in [0, 38]$, UTF-8 max 4 bytes, Unicode UAX #15 Stream-Safe 30 non-starters) are **Class 1 Hard Laws**. Operational caps (`[limits.regex].max_dfa_states`, `max_pattern_bytes`, `max_nfa_states`, `max_dfa_cache_bytes`) are **Class 2 Configurable Policies** in `gift.toml`.
6. **Zero-Drift Wall 2 Kernel Alignment:** The `I256` checked arithmetic and `0x08 EuclidScale` verifier inside Wall 2 `gift-verifier` execute the **exact same** two's-complement limb algorithms specified in Part 1, adding **+0 external crates** and **+0 new Wall 2 opcodes**.

---

## Part 1: Bit-Exact `I256` Financial & `0x08 EuclidScale` Kernels

### 1.1 Exact `I256` and `U256` Representation & Memory Layout

#### 1.1.1 Canonical Layout
Both `U256` (unsigned 256-bit integer) and `I256` (signed two's-complement 256-bit integer) are fixed-size 32-byte value types with deterministic little-endian 64-bit limb order:

```text
Struct U256 (repr(C, align(8)), size = 32 bytes):
  limbs: [u64; 4]
  Value(U256) = limbs[0] + limbs[1]*2^64 + limbs[2]*2^128 + limbs[3]*2^192
  Range: [0, 2^256 - 1]

Struct I256 (repr(C, align(8)), size = 32 bytes):
  limbs: [u64; 4]   // standard two's-complement bit pattern
  Sign bit s = (limbs[3] >> 63) & 1
  Value(I256) = -s * 2^255 + (limbs[3] & 0x7FFF_FFFF_FFFF_FFFF)*2^192
                + limbs[2]*2^128 + limbs[1]*2^64 + limbs[0]
  Range: [-2^255, 2^255 - 1]
```

#### 1.1.2 Canonical Constants & Bitwise Predicates

| Constant / Predicate | Exact Bit-Level Definition (`limbs = [l0, l1, l2, l3]`) |
| :--- | :--- |
| `I256::ZERO` | `[0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000]` |
| `I256::ONE` | `[0x0000_0000_0000_0001, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000]` |
| `I256::NEG_ONE` | `[0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF]` |
| `I256::MIN` ($-2^{255}$) | `[0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x8000_0000_0000_0000]` |
| `I256::MAX` ($2^{255}-1$) | `[0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF, 0x7FFF_FFFF_FFFF_FFFF]` |
| `is_zero(x)` | `(x.limbs[0] \| x.limbs[1] \| x.limbs[2] \| x.limbs[3]) == 0` |
| `is_neg(x)` | `(x.limbs[3] >> 63) != 0` |
| `is_odd(x)` | `(x.limbs[0] & 1) == 1` |
| `cmp_signed(a, b)` | Compare `a.limbs[3] as i64` vs `b.limbs[3] as i64`; if equal, compare `limbs[2]`, `limbs[1]`, `limbs[0]` as `u64`. |

#### 1.1.3 Lossless Widening (`i128 -> I256`) & Checked Narrowing (`I256 -> Option<i128>`)

```text
Algorithm from_i128(v: i128) -> I256:
  bits: u128 = v as u128                    // two's-complement bit cast (total, zero UB)
  l0: u64 = (bits & 0xFFFF_FFFF_FFFF_FFFF) as u64
  l1: u64 = (bits >> 64) as u64
  sign_ext: u64 = if v < 0 { 0xFFFF_FFFF_FFFF_FFFF } else { 0x0000_0000_0000_0000 }
  return I256 { limbs: [l0, l1, sign_ext, sign_ext] }

Algorithm try_into_i128(x: I256) -> Option<i128>:
  sign_bit: u64 = x.limbs[1] >> 63
  expected_hi: u64 = if sign_bit == 1 { 0xFFFF_FFFF_FFFF_FFFF } else { 0 }
  if x.limbs[2] != expected_hi || x.limbs[3] != expected_hi:
    return None                              // value outside [-2^127, 2^127 - 1]
  bits: u128 = (x.limbs[0] as u128) | ((x.limbs[1] as u128) << 64)
  return Some(bits as i128)
```

**Proof of Narrowing Exactness:** An `I256` fits in `i128` iff bits `127..=255` are all equal (all `0` for $[0, 2^{127}-1]$ or all `1` for $[-2^{127}, -1]$). Checking `limbs[2] == expected_hi && limbs[3] == expected_hi` where `expected_hi` replicates bit 127 (`limbs[1] >> 63`) is necessary and sufficient. $\blacksquare$

#### 1.1.4 Exact `POW10_U256[0..=76]` Constant Table
Because $10^{76} < 2^{253} < 2^{255} - 1 < 10^{77}$, every power $10^k$ for $0 \le k \le 76$ fits losslessly in both `U256` and positive `I256`. The static `.rodata` table `POW10_U256: [U256; 77]` occupies $77 \times 32 = 2{,}464$ bytes and is generated deterministically at build time by exact recurrence `POW10[0] = 1`, `POW10[k] = mul_u256_u64(POW10[k-1], 10)`. Selected normative verification anchors:

| $k$ | `limbs[0]` | `limbs[1]` | `limbs[2]` | `limbs[3]` |
| :---: | :---: | :---: | :---: | :---: |
| `0` | `0x0000_0000_0000_0001` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` |
| `2` | `0x0000_0000_0000_0064` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` |
| `8` | `0x0000_0000_05F5_E100` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` |
| `18` | `0x0DE0_B6B3_A764_0000` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` |
| `38` | `0x098A_2240_0000_0000` | `0x4B3B_4CA8_5A86_C47A` | `0x0000_0000_0000_0000` | `0x0000_0000_0000_0000` |
| `76` | `0x0000_0000_0000_0000` | `0x7775_A5F1_7195_1000` | `0x0764_B4AB_E865_2979` | `0x161B_CCA7_1199_15B5` |

---

### 1.2 Bit-Exact Two's-Complement `add`, `sub`, `neg`, and `unsigned_abs`

All four operations execute in constant time ($O(1)$, 4 limbs, zero branches on carry propagation) with zero `unsafe` and zero overflow UB:

```text
Algorithm i256_checked_add(a: I256, b: I256) -> Option<I256>:
  out: [u64; 4] = [0; 4]
  carry: u64 = 0
  for i in 0..4:
    (s1, c1) = a.limbs[i].overflowing_add(b.limbs[i])
    (s2, c2) = s1.overflowing_add(carry)
    out[i] = s2
    carry = (c1 as u64) | (c2 as u64)       // at most one of c1, c2 can be true (max 2^64-1 + 2^64-1 + 1 = 2^65 - 1)
  // Two's-complement signed overflow iff operands share sign and result flips sign:
  a_neg = (a.limbs[3] >> 63) != 0
  b_neg = (b.limbs[3] >> 63) != 0
  r_neg = (out[3] >> 63) != 0
  if (a_neg == b_neg) && (r_neg != a_neg):
    return None
  return Some(I256 { limbs: out })

Algorithm i256_checked_sub(a: I256, b: I256) -> Option<I256>:
  out: [u64; 4] = [0; 4]
  borrow: u64 = 0
  for i in 0..4:
    (d1, b1) = a.limbs[i].overflowing_sub(b.limbs[i])
    (d2, b2) = d1.overflowing_sub(borrow)
    out[i] = d2
    borrow = (b1 as u64) | (b2 as u64)
  // Signed subtraction overflow iff operands have opposite signs and result disagrees with a:
  a_neg = (a.limbs[3] >> 63) != 0
  b_neg = (b.limbs[3] >> 63) != 0
  r_neg = (out[3] >> 63) != 0
  if (a_neg != b_neg) && (r_neg != a_neg):
    return None
  return Some(I256 { limbs: out })

Algorithm i256_unsigned_abs(a: I256) -> U256:
  if (a.limbs[3] >> 63) == 0:
    return U256 { limbs: a.limbs }
  // Two's-complement negation into U256: total even for I256::MIN (-2^255 -> +2^255)
  out: [u64; 4] = [0; 4]
  carry: u64 = 1
  for i in 0..4:
    (s, c) = (!a.limbs[i]).overflowing_add(carry)
    out[i] = s
    carry = c as u64
  return U256 { limbs: out }

Algorithm i256_checked_neg(a: I256) -> Option<I256>:
  if a == I256::MIN:
    return None                              // -(-2^255) = 2^255 > I256::MAX
  return Some(I256 { limbs: i256_unsigned_abs_negate_uncond(a) })
```

**Soundness of `carry = (c1 as u64) | (c2 as u64)`:** Because $a_i, b_i \le 2^{64}-1$ and $\text{carry} \in \{0, 1\}$, $a_i + b_i + \text{carry} \le 2^{65} - 1$. If `c1` is true, then $s_1 = a_i + b_i - 2^{64} \le 2^{64} - 2$, so adding $\text{carry} \le 1$ yields $s_1 + \text{carry} \le 2^{64} - 1$, making `c2` strictly false. Thus `c1` and `c2` are mutually exclusive and `c1 | c2` is exact without overflow. $\blacksquare$

---

### 1.3 Bit-Exact Multiplication Kernels (`i128 × i128 -> I256`, `U256 × U256 -> U512`, `I256 × I256 -> Option<I256>`)

#### 1.3.1 Core `U256 × U256 -> U512` Widening Product (Zero Overflow UB)
Let $a = \sum_{i=0}^{3} a_i B^i$ and $b = \sum_{j=0}^{3} b_j B^j$ with $B = 2^{64}$. The exact 512-bit product $p = \sum_{k=0}^{7} p_k B^k$ is computed using `u128` double-word arithmetic:

```text
Algorithm u256_mul_wide(a: U256, b: U256) -> [u64; 8]:
  p: [u64; 8] = [0; 8]
  for i in 0..4:
    carry: u128 = 0
    ai: u128 = a.limbs[i] as u128
    for j in 0..4:
      // Max value: (2^64 - 1)*(2^64 - 1) + (2^64 - 1) + (2^64 - 1)
      //          = 2^128 - 2*2^64 + 1 + 2*2^64 - 2 = 2^128 - 1 <= u128::MAX!
      acc: u128 = ai * (b.limbs[j] as u128) + (p[i + j] as u128) + carry
      p[i + j] = (acc & 0xFFFF_FFFF_FFFF_FFFF) as u64
      carry = acc >> 64                      // strictly <= 2^64 - 1
    p[i + 4] = carry as u64
  return p
```

**No-Overflow Invariant Proof:** At every inner step, `acc <= (2^64 - 1)^2 + (2^64 - 1) + (2^64 - 1) = 2^128 - 1 = u128::MAX`. Therefore `acc` **never** overflows `u128`, and `carry = acc >> 64 <= 2^64 - 1` fits losslessly in `u64`. $\blacksquare$

#### 1.3.2 Total Lossless `i128 × i128 -> I256` Kernel (Used by `Decimal<S>` & `FxQuote`)

**Lemma 1.1 (Intermediate Overflow Impossibility):** For any $m_1, m_2 \in [-2^{127}, 2^{127}-1]$,
$$|m_1 \cdot m_2| \le 2^{127} \cdot 2^{127} = 2^{254} < 2^{255} - 1 = \mathrm{I256::MAX}.$$
Hence the exact product of two `i128` mantissas **always** fits losslessly in `I256` with zero overflow.

```text
Algorithm i256_mul_i128_exact(a: i128, b: i128) -> I256:
  neg: bool = (a < 0) ^ (b < 0)
  ua: u128 = a.unsigned_abs()                // total even on i128::MIN (2^127)
  ub: u128 = b.unsigned_abs()
  a0 = (ua & 0xFFFF_FFFF_FFFF_FFFF) as u64; a1 = (ua >> 64) as u64
  b0 = (ub & 0xFFFF_FFFF_FFFF_FFFF) as u64; b1 = (ub >> 64) as u64
  // 2x2 limb product into 4 limbs (256 bits, max 2^254):
  t00: u128 = (a0 as u128) * (b0 as u128)
  t01: u128 = (a0 as u128) * (b1 as u128)
  t10: u128 = (a1 as u128) * (b0 as u128)
  t11: u128 = (a1 as u128) * (b1 as u128)
  l0 = t00 as u64
  // Mid sum: (t00 >> 64) + (t01 & MASK64) + (t10 & MASK64) <= 3*(2^64 - 1) < 2^66
  mid_lo: u128 = (t00 >> 64) + (t01 & 0xFFFF_FFFF_FFFF_FFFF) + (t10 & 0xFFFF_FFFF_FFFF_FFFF)
  l1 = mid_lo as u64
  mid_hi: u128 = (mid_lo >> 64) + (t01 >> 64) + (t10 >> 64) + (t11 & 0xFFFF_FFFF_FFFF_FFFF)
  l2 = mid_hi as u64
  l3 = ((mid_hi >> 64) + (t11 >> 64)) as u64 // strictly <= 2^62 (since ua*ub <= 2^254)
  mag = U256 { limbs: [l0, l1, l2, l3] }
  return u256_apply_sign_unchecked_fits(mag, neg)
```

#### 1.3.3 Checked `I256 × I256 -> Option<I256>` (Used by Wall 2 `0x06 Farkas` Linear Combinations)

```text
Algorithm i256_checked_mul(a: I256, b: I256) -> Option<I256>:
  if a.is_zero() || b.is_zero():
    return Some(I256::ZERO)
  neg = a.is_neg() ^ b.is_neg()
  wide: [u64; 8] = u256_mul_wide(i256_unsigned_abs(a), i256_unsigned_abs(b))
  if (wide[4] | wide[5] | wide[6] | wide[7]) != 0:
    return None                              // magnitude >= 2^256
  mag = U256 { limbs: [wide[0], wide[1], wide[2], wide[3]] }
  return u256_to_i256_signed(mag, neg)

Algorithm u256_to_i256_signed(mag: U256, neg: bool) -> Option<I256>:
  if !neg:
    if (mag.limbs[3] >> 63) != 0:
      return None                            // mag >= 2^255 > I256::MAX
    return Some(I256 { limbs: mag.limbs })
  else:
    // Allowed negative magnitude: mag <= 2^255 (exact I256::MIN when mag == 2^255)
    if (mag.limbs[3] >> 63) != 0:
      if mag.limbs == [0, 0, 0, 0x8000_0000_0000_0000]:
        return Some(I256::MIN)
      return None                            // mag > 2^255
    // Negate mag (<= 2^255 - 1) in two's complement:
    out: [u64; 4] = [0; 4]
    carry: u64 = 1
    for i in 0..4:
      (s, c) = (!mag.limbs[i]).overflowing_add(carry)
      out[i] = s
      carry = c as u64
    return Some(I256 { limbs: out })
```

---

### 1.4 Bit-Exact Knuth Algorithm D `divmod` (`U512 / U256` & `U256 / U256`) and Signed Euclidean Division

To support **both** `I256 / I256` (used by `Decimal<S>` multiplication scaling and `0x08 EuclidScale`) **and** `U512 / U256` (used by `Decimal<S>` division when $S_{\text{out}} + S_2 - S_1 \in [39, 76]$), `gift-core-axioms` specifies a single unified base-$B$ ($B = 2^{64}$) Knuth TAOCP Vol. 2 §4.3.1 Algorithm D kernel over fixed stack buffers (`u: [u64; 9]`, `v: [u64; 4]`, `q: [u64; 8]`), requiring **<= 256 bytes of stack**, **0 heap**, and **0 `unsafe`**.

#### 1.4.1 Exact Knuth Algorithm D Specification (`u_limbs[0..m] / v_limbs[0..n]`)

**Preconditions:**
- $1 \le n \le 4$ with `v[n-1] != 0` (if all `v[i] == 0`, return `None` / `DivByZero`).
- $1 \le m \le 8$ with `u[m-1] != 0` (if all `u[i] == 0` or $m < n$, immediately return `(0, u)`).

**Fast Path 1 — Single-Limb Divisor ($n = 1$, $v = v_0 > 0$):**
```text
rem: u128 = 0
q: [u64; 8] = [0; 8]
v0: u128 = v[0] as u128
for j in (0..m).rev():
  cur: u128 = (rem << 64) | (u[j] as u128)
  q[j] = (cur / v0) as u64                   // exact: cur < v0 * 2^64 => cur / v0 <= 2^64 - 1
  rem = cur % v0
return (q, U256 { limbs: [rem as u64, 0, 0, 0] })
```

**General Multi-Limb Path ($2 \le n \le 4$, $m \ge n$):**
```text
// Step D1 (Normalize): shift left by s so that v_norm[n-1] >= 2^63 (B/2)
s: u32 = v[n - 1].leading_zeros()            // 0 <= s <= 63
vn: [u64; 4] = [0; 4]
un: [u64; 9] = [0; 9]                        // m + 1 limbs (max 9)
if s == 0:
  for i in 0..n: vn[i] = v[i]
  for i in 0..m: un[i] = u[i]
  un[m] = 0
else:
  for i in (1..n).rev(): vn[i] = (v[i] << s) | (v[i - 1] >> (64 - s))
  vn[0] = v[0] << s
  un[m] = u[m - 1] >> (64 - s)
  for i in (1..m).rev(): un[i] = (u[i] << s) | (u[i - 1] >> (64 - s))
  un[0] = u[0] << s

q: [u64; 8] = [0; 8]
vn_hi: u128 = vn[n - 1] as u128              // guaranteed >= 2^63
vn_lo: u128 = vn[n - 2] as u128              // safe because n >= 2

// Step D2 (Main Loop): j from (m - n) down to 0
for j in (0..=(m - n)).rev():
  // Step D3 (Compute trial quotient q_hat and trial remainder r_hat):
  u_hi: u128 = un[j + n] as u128
  u_mid: u128 = un[j + n - 1] as u128
  u_lo: u128 = un[j + n - 2] as u128
  let (mut q_hat, mut r_hat): (u128, u128) =
    if u_hi >= vn_hi:
      // Clamp q_hat to B - 1 = u64::MAX; r_hat = (u_hi*B + u_mid) - (B-1)*vn_hi
      // Note: since u_hi == vn_hi (invariant u < v * B^(j+1)), r_hat = u_mid + vn_hi
      (0xFFFF_FFFF_FFFF_FFFFu128, u_mid + vn_hi)
    else:
      let num: u128 = (u_hi << 64) | u_mid
      (num / vn_hi, num % vn_hi)

  // Refine q_hat while r_hat < B and q_hat * vn[n-2] > B * r_hat + un[j+n-2]:
  // Runs at most TWICE (Knuth Theorem B: q_hat - 2 <= q_j <= q_hat).
  while r_hat < (1u128 << 64):
    if q_hat * vn_lo > ((r_hat << 64) | u_lo):
      q_hat -= 1
      r_hat += vn_hi
    else:
      break

  // Step D4 (Multiply and Subtract: un[j..=j+n] -= q_hat * vn[0..n]):
  // Track exact signed borrow via 2-step u128 subtraction without underflow UB:
  mul_carry: u128 = 0
  sub_borrow: u64 = 0
  for i in 0..n:
    prod: u128 = q_hat * (vn[i] as u128) + mul_carry
    prod_lo: u64 = (prod & 0xFFFF_FFFF_FFFF_FFFF) as u64
    mul_carry = prod >> 64
    (d1, b1) = un[j + i].overflowing_sub(prod_lo)
    (d2, b2) = d1.overflowing_sub(sub_borrow)
    un[j + i] = d2
    sub_borrow = (b1 as u64) | (b2 as u64)
  (d_top1, b_top1) = un[j + n].overflowing_sub(mul_carry as u64)
  (d_top2, b_top2) = d_top1.overflowing_sub(sub_borrow)
  un[j + n] = d_top2
  underflow: bool = b_top1 || b_top2

  // Step D5 & D6 (Test Remainder & Add Back if borrow occurred):
  // Occurs with probability <= 2/B (~1.08e-19); must be explicitly exercised by golden vectors!
  if underflow:
    q_hat -= 1
    add_carry: u64 = 0
    for i in 0..n:
      (s1, c1) = un[j + i].overflowing_add(vn[i])
      (s2, c2) = s1.overflowing_add(add_carry)
      un[j + i] = s2
      add_carry = (c1 as u64) | (c2 as u64)
    // Add final carry into un[j + n], discarding carry-out (cancels the borrow):
    un[j + n] = un[j + n].wrapping_add(add_carry)

  q[j] = q_hat as u64

// Step D8 (Unnormalize Remainder): right-shift un[0..n] by s bits
rem: [u64; 4] = [0; 4]
if s == 0:
  for i in 0..n: rem[i] = un[i]
else:
  for i in 0..(n - 1):
    rem[i] = (un[i] >> s) | (un[i + 1] << (64 - s))
  rem[n - 1] = un[n - 1] >> s

return (q, U256 { limbs: rem })
```

#### 1.4.2 Signed `I256` Euclidean Division (`div_rem_euclid`) & Truncating Division (`div_rem_trunc`)

Gift's `DivEuclid` / `RemEuclid` and `0x08 EuclidScale` require **Euclidean division**:
$$a = q \cdot b + r \quad \text{with} \quad 0 \le r < |b|.$$

```text
Algorithm i256_div_rem_euclid(a: I256, b: I256) -> Option<(I256, I256)>:
  if b.is_zero():
    return None                              // CoreErr::DivByZero
  if a == I256::MIN && b == I256::NEG_ONE:
    return None                              // (-2^255) / (-1) = +2^255 > I256::MAX

  a_neg = a.is_neg()
  b_neg = b.is_neg()
  ua = i256_unsigned_abs(a)
  ub = i256_unsigned_abs(b)
  (uq, ur) = u256_div_rem_knuth_d(ua, ub)    // ua = uq * ub + ur, 0 <= ur < ub

  // First construct truncated quotient q_t (sign = a_neg ^ b_neg):
  q_t = u256_to_i256_signed(uq, a_neg ^ b_neg)?
  if !a_neg || ur.is_zero():
    // a >= 0 or exact division: r = ur >= 0 already satisfies 0 <= r < |b|
    r = u256_to_i256_signed(ur, false)?
    return Some((q_t, r))
  else:
    // a < 0 and ur > 0: a = q_t * b - ur.
    // To make r > 0:
    //   If b > 0: a = (q_t - 1) * b + (ub - ur)
    //   If b < 0: a = (q_t + 1) * b + (ub - ur)
    r_euclid_u = u256_sub_exact(ub, ur)      // 0 < ub - ur < ub <= 2^255
    // Note: if ub == 2^255 (b == I256::MIN) and ur > 0, then ub - ur <= 2^255 - 1 <= I256::MAX!
    r = I256 { limbs: r_euclid_u.limbs }
    q = if !b_neg {
      i256_checked_sub(q_t, I256::ONE)?
    } else {
      i256_checked_add(q_t, I256::ONE)?
    }
    return Some((q, r))
```

**Edge-Case Soundness Check (`b == I256::MIN`):** If $b = -2^{255}$ and $a < 0$ with $a > -2^{255}$, then $u_a < u_b = 2^{255}$, so $u_q = 0$, $u_r = |a| \in [1, 2^{255}-1]$, $q_t = 0$, $q = q_t + 1 = 1$, and $r = 2^{255} - |a| \in [1, 2^{255}-1] \le \mathrm{I256::MAX}$. Check: $q \cdot b + r = 1 \cdot (-2^{255}) + (2^{255} - |a|) = -|a| = a$. Zero overflow! $\blacksquare$

---

### 1.5 Exact Single-Rounding `Decimal<S>` Multiplication & Division

Per Doc `40_` §2.2 and Doc `52_` §3 (`std.num`), `Decimal<S>` represents $m \cdot 10^{-S}$ where $m \in [-2^{127}, 2^{127}-1]$ (`i128`) and $S \in [0, 38]$ (`u8`).

#### 1.5.1 Unified Single-Rounding Kernel (`round_euclid_ratio`)
Given an exact signed rational $N / D$ with $D > 0$, we first compute the exact Euclidean floor division:
$$N = q_{\text{fl}} \cdot D + r, \qquad 0 \le r < D.$$
To compare $2r$ against $D$ **without ever overflowing $2r$**, define the exact half-comparison helper:
$$\mathrm{cmp\_half}(r, D) \;\triangleq\; \mathrm{cmp\_u256}(r,\; D - r) \in \{\text{Less},\; \text{Equal},\; \text{Greater}\}.$$
Because $0 \le r < D$, $D - r$ is strictly positive and never underflows; $r \lesseqgtr D - r \iff 2r \lesseqgtr D$ identically over $\mathbb{Z}$!

```text
Enum RoundingMode (matches Doc 52 std.num):
  HalfEven   // Banker's rounding (ties to even)
  HalfUp     // Financial half-away-from-zero (+2.5 -> +3, -2.5 -> -3)
  Floor      // Toward -infinity
  Ceiling    // Toward +infinity (aliased Ceil in Wall 2 / Doc 40)
  Truncate   // Toward 0 (aliased Trunc in Wall 2 / Doc 40)

Algorithm apply_rounding(
  n_is_neg: bool,
  q_fl: I256,           // exact floor(N / D)
  r: U256,              // exact Euclidean remainder, 0 <= r < D
  d: U256,              // divisor D > 0
  mode: RoundingMode,
) -> Option<(I256, I256)>:  // returns (q_rounded, signed_residual rho = N - q_rounded * D)
  if r.is_zero():
    return Some((q_fl, I256::ZERO))

  let round_up: bool = match mode {
    Floor => false,
    Ceiling => true,
    Truncate => n_is_neg,                    // for N < 0, floor(N/D) + 1 moves toward 0
    HalfEven => match cmp_u256(r, u256_sub_exact(d, r)) {
      Less => false,
      Greater => true,
      Equal => q_fl.is_odd(),                // if floor is odd, floor+1 is even
    },
    HalfUp => match cmp_u256(r, u256_sub_exact(d, r)) {
      Less => false,
      Greater => true,
      Equal => !n_is_neg,                    // N > 0: +1 moves away from 0; N < 0: floor already away from 0
    },
  }

  if !round_up:
    // q = q_fl, residual rho = N - q_fl * D = +r  (0 < r < D)
    rho = u256_to_i256_signed(r, false)?
    return Some((q_fl, rho))
  else:
    // q = q_fl + 1, residual rho = N - (q_fl + 1) * D = -(D - r)  (-(D-1) <= rho < 0)
    q = i256_checked_add(q_fl, I256::ONE)?
    rho_mag = u256_sub_exact(d, r)
    rho = u256_to_i256_signed(rho_mag, true)?
    return Some((q, rho))
```

#### 1.5.2 Normative Rounding Verification Matrix (All 5 Modes)

| Exact Value $N/D$ | `Floor` $(q, \rho)$ | `Ceiling` $(q, \rho)$ | `Truncate` $(q, \rho)$ | `HalfEven` $(q, \rho)$ | `HalfUp` $(q, \rho)$ |
| :---: | :---: | :---: | :---: | :---: | :---: |
| $+25 / 10 = +2.5$ | $(+2, +5)$ | $(+3, -5)$ | $(+2, +5)$ | $(+2, +5)$ | $(+3, -5)$ |
| $+35 / 10 = +3.5$ | $(+3, +5)$ | $(+4, -5)$ | $(+3, +5)$ | $(+4, -5)$ | $(+4, -5)$ |
| $-25 / 10 = -2.5$ | $(-3, +5)$ | $(-2, -5)$ | $(-2, -5)$ | $(-2, -5)$ | $(-3, +5)$ |
| $-35 / 10 = -3.5$ | $(-4, +5)$ | $(-3, -5)$ | $(-3, -5)$ | $(-4, +5)$ | $(-4, +5)$ |
| $+21 / 10 = +2.1$ | $(+2, +1)$ | $(+3, -9)$ | $(+2, +1)$ | $(+2, +1)$ | $(+2, +1)$ |
| $-21 / 10 = -2.1$ | $(-3, +9)$ | $(-2, -1)$ | $(-2, -1)$ | $(-2, -1)$ | $(-2, -1)$ |

Notice that in **every single cell**, the exact conservation identity $N = q \cdot D + \rho$ holds identically over $\mathbb{Z}$!

#### 1.5.3 Exact Single-Rounding `Decimal<S>` Multiplication (`dec_mul_quantize`)
Given $a = m_1 \cdot 10^{-S_1}$, $b = m_2 \cdot 10^{-S_2}$, target scale $S_{\text{out}} \in [0, 38]$, and `mode`:
1. Compute exact lossless $P = \text{i256\_mul\_i128\_exact}(m_1, m_2)$ ($|P| \le 2^{254}$, zero overflow).
2. Let $\Delta = (S_1 + S_2) - S_{\text{out}} \in [-38, +76]$.
3. **Case $\Delta = 0$:** Return `try_into_i128(P)` (error `Overflow` if out of `i128`).
4. **Case $\Delta < 0$ (upscaling by $10^{-\Delta}$ where $1 \le -\Delta \le 38$):** Compute `P_scaled = i256_checked_mul(P, POW10_I256[-Delta])?`, return `try_into_i128(P_scaled)?` (zero rounding, exact $\rho = 0$).
5. **Case $\Delta > 0$ (downscaling by $D = 10^{\Delta}$ where $1 \le \Delta \le 76$):**
   - Since $D = 10^{\Delta} \le 10^{76} < 2^{253} < \mathrm{I256::MAX}$, $D$ fits losslessly in `U256` / `I256`.
   - Compute `(q_fl, r) = i256_div_rem_euclid(P, POW10_I256[Delta])`.
   - Compute `(q, rho) = apply_rounding(P.is_neg(), q_fl, r, POW10_U256[Delta], mode)?`.
   - Narrow `q_out = try_into_i128(q)?` -> return `(Decimal<S_out>(q_out), rho)`.

#### 1.5.4 Exact Single-Rounding `Decimal<S>` Division (`dec_div_quantize`)
Given $a = m_1 \cdot 10^{-S_1}$, $b = m_2 \cdot 10^{-S_2}$ ($m_2 \ne 0$, else `DivByZero`), target scale $S_{\text{out}} \in [0, 38]$, and `mode`:
We want to round the exact rational:
$$\frac{m_1 \cdot 10^{-S_1}}{m_2 \cdot 10^{-S_2}} \cdot 10^{S_{\text{out}}} = \frac{m_1 \cdot 10^{S_{\text{out}} + S_2 - S_1}}{m_2}.$$
Let $k = S_{\text{out}} + S_2 - S_1 \in [-38, +76]$, and normalize sign so denominator $D > 0$ (`neg = (m1 < 0) ^ (m2 < 0)`):
- **Case $k \ge 0$ ($0 \le k \le 76$):**
  - Numerator magnitude $U_N = |m_1| \cdot 10^k \le 2^{127} \cdot 10^{76} < 2^{380}$, computed losslessly in `U512` (`u256_mul_wide(|m1|, POW10_U256[k])`, uses at most 6 limbs!).
  - Denominator magnitude $U_D = |m_2| \le 2^{127}$ (2 limbs).
  - Run Knuth-D `u512_div_rem_u256(U_N, U_D) -> (U_q, U_r)`.
  - Check quotient magnitude fits in `I256` (if `U_q[4..8] != 0`, return `Overflow`).
  - Adjust `(U_q, U_r)` to Euclidean floor `(q_fl, r_euclid)` for sign `neg`, call `apply_rounding(neg, q_fl, r_euclid, U_D, mode)?`, narrow `try_into_i128(q)?`.
- **Case $k < 0$ ($1 \le -k \le 38$):**
  - Numerator magnitude $U_N = |m_1| \le 2^{127}$ (2 limbs).
  - Denominator magnitude $U_D = |m_2| \cdot 10^{-k} \le 2^{127} \cdot 10^{38} < 2^{254}$, fits losslessly in `U256` (`u256_mul_wide` low 4 limbs)!
  - Run Knuth-D `u256_div_rem(U_N, U_D) -> (U_q, U_r)`, adjust to Euclidean floor, call `apply_rounding(...)`, narrow `try_into_i128(q)?`.

**Theorem 1.2 (Zero-Double-Rounding Completeness Across $[0, 38]^3$):** For **every** triple $(S_1, S_2, S_{\text{out}}) \in [0, 38]^3$ and **every** $m_1, m_2 \in [-2^{127}, 2^{127}-1]$ ($m_2 \ne 0$), both `dec_mul_quantize` and `dec_div_quantize` perform **strictly one rounding operation** on the exact mathematical rational value, with zero intermediate overflow and bit-exact identical output across `Rust-0`, `gift-vm`, and Wall 2. $\blacksquare$

---

### 1.6 Exact `FxQuote.convert` & Wall 2 `0x08 EuclidScale` Proof and Remainder Conservation

#### 1.6.1 Exact Algebraic Identity
Per Doc `40_` §2.3 and Doc `52_` §4 (`std.money`):
- `sold: Money<Src>` has mantissa $q_{\text{src}} \in \mathbb{Z}$ (`i128`) at scale $S_{\text{src}} = \text{Src.SCALE} \in [0, 18]$.
- `quote.rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8>` has strictly positive mantissa $r \in \mathbb{Z}_{>0}$ (`i128`) at scale $S_{\text{rate}} = 8$.
- `bought: Money<Dst>` has mantissa $q_{\text{dst}} \in \mathbb{Z}$ (`i128`) at scale $S_{\text{dst}} = \text{Dst.SCALE} \in [0, 18]$.

Define the net scale shift:
$$k \;\triangleq\; S_{\text{src}} + 8 - S_{\text{dst}}.$$

- **Standard Case ($k \ge 0$, covering 100% of ISO-4217 pairs such as USD/EUR $k=8$, USD/JPY $k=10$, JPY/USD $k=6$, USD/BHD $k=7$):**
  $$q_{\text{src}} \cdot r \;=\; q_{\text{dst}} \cdot 10^{k} \;+\; \rho \qquad (\text{i.e., } \mathrm{sold} \cdot \mathrm{rate} = \mathrm{bought} \cdot 10^k + \mathrm{rounding\_residual})$$
  where $\rho \in \mathbb{Z}$ is the exact signed integer residual in units of $10^{-(S_{\text{src}} + 8)} = 10^{-(S_{\text{dst}} + k)}$.
- **Upscaling Case ($k < 0$, e.g., JPY $S_{\text{src}} = 0$ converting to an 18-decimal token $S_{\text{dst}} = 18$, where $k = -10$):**
  $$q_{\text{src}} \cdot r \cdot 10^{-k} \;=\; q_{\text{dst}} \cdot 10^{0} \;+\; \rho \qquad (\text{with } \rho = 0 \text{ identically, exact upscaling}).$$

In unified form, let $k_{\text{lhs}} = \max(0, -k)$ and $k_{\text{rhs}} = \max(0, k)$. Then:
$$q_{\text{src}} \cdot r \cdot 10^{k_{\text{lhs}}} \;=\; q_{\text{dst}} \cdot 10^{k_{\text{rhs}}} \;+\; \rho.$$

#### 1.6.2 `GFC1 v2` Binary Encoding & Wall 2 `0x08 EuclidScale` Verifier Algorithm

Wall 2 `gift-verifier` checks opcode `0x08 EuclidScale` directly over `I256` with **+0 external crates**:

```text
GFC1 v2 Proof Step — Opcode 0x08 (EuclidScale):
  u8   opcode          = 0x08
  u8   rounding_mode   = 0:HalfEven | 1:HalfUp | 2:Floor | 3:Ceiling | 4:Truncate
  u8   k_lhs           // 0..=38 (power of 10 on LHS)
  u8   k_rhs           // 0..=76 (power of 10 on RHS)
  u32  term_a          // M0-ANF TermId for sold mantissa (q_src)
  u32  term_b          // M0-ANF TermId for rate mantissa (r > 0)
  u32  term_q          // M0-ANF TermId for bought mantissa (q_dst)
  u32  term_rho        // M0-ANF TermId for signed rounding residual (rho)

Wall 2 Verification Kernel (check_euclid_scale):
  1. Validate k_lhs <= 38, k_rhs <= 76, rounding_mode <= 4.
     Validate term_a, term_b, term_q, term_rho are in-scope M0-ANF integer terms.
  2. Emit the exact linear-arithmetic ground axiom clause into the active Wall 2
     Farkas/EUF context (when concrete values are instantiated in 0x0005 WITNESS or
     symbolic terms are bound by M0-ANF):
       (A) Exact Conservation Identity:
             lhs = checked_mul(checked_mul(a, b), POW10[k_lhs])
             rhs = checked_add(checked_mul(q, POW10[k_rhs]), rho)
             REQUIRE lhs == rhs
       (B) Mode-Specific Residual Bound (D = POW10[k_rhs], H = D / 2):
             - Floor:     0 <= rho < D
             - Ceiling:   -D < rho <= 0
             - Truncate:  (a * b >= 0 => 0 <= rho < D) AND (a * b <= 0 => -D < rho <= 0)
             - HalfEven:  -H <= rho <= H
                          AND (|rho| == H => q is even, i.e., (q & 1) == 0)
             - HalfUp:    -H <= rho <= H
                          AND (rho == +H => a * b < 0)
                          AND (rho == -H => a * b > 0)
  3. Any I256 overflow in step 2A or violation of 2B immediately rejects the GFC1 v2
     bundle with E-VER-WALL2-REJECT (fail-closed).
```

#### 1.6.3 Remainder Conservation Theorem (`FxLeg<Src, Dst>` Accounting Closure)

**Theorem 1.3 (Exact Value Conservation Across `FxQuote.convert`):**  
Let `leg = FxQuote.convert(sold, quote, mode)` produce `(sold, bought, rounding_residual)` where `rounding_residual` stores the exact sub-unit remainder $\rho \cdot 10^{-(S_{\text{dst}} + k_{\text{rhs}})}$ tagged with `DimCurrency<Dst>`. Then:
1. **Exact Conservation:** $\mathrm{val}(\mathrm{sold}) \cdot \mathrm{val}(\mathrm{rate}) = \mathrm{val}(\mathrm{bought}) + \mathrm{val}(\mathrm{rounding\_residual})$ holds **identically over $\mathbb{Q}$** with zero lost sub-units.
2. **Per-Currency `conserves` Decidability:** Because `sold` has dimension `DimCurrency<Src>` and both `bought` and `rounding_residual` have dimension `DimCurrency<Dst>`, double-entry ledger conservation splits into two independent `QF_LIA` sums ($\Delta \Sigma_{\mathrm{Src}} = 0$ and $\Delta \Sigma_{\mathrm{Dst}} = 0$ including the `Dst` rounding-dust sub-account), discharged in Wall 2 solely by `0x06 Farkas` + `0x08 EuclidScale` + `0x15 MapDelta`. $\blacksquare$

---

## Part 2: Timezone-Safe Civil Recurrence & DST Disambiguation State Machine (`std.cron` / `jiff`)

### 2.1 Architectural Separation & Static UTC-Anchor Ban

Adding fixed seconds (`+ 86_400s`) to a UTC `WallTime` silently drifts across Daylight Saving Time (DST) transitions (where local days have 23 or 25 hours) and fails when governments change timezone offsets. Gift v1.0 enforces a strict **two-layer civil-time architecture**:

1. **Static UTC-Anchor Ban (`E-EFF-CRON-UTC-RECURRENCE`, Doc `44_` #55):** Constructing a recurring `std.cron` schedule from `WallTime` or `TzId::UTC` when a regional civil recurrence is intended is statically rejected unless explicitly declared as an invariant UTC infrastructure timer. All human/business recurrences operate on `(CivilRecurrence, TzId, Disambiguation)`.
2. **Exact Separation of Disambiguation vs. Concurrency Overlap Policies (SSOT Lock):**
   - **DST Disambiguation (`std.time.Disambiguation`):** Resolves *calendar-to-instant* mapping on DST transition days:
     - `GapPolicy = | Skip | ShiftForward` (spring-forward non-existent local times)
     - `OverlapPolicy = | First | Second` (fall-back ambiguous local times)
   - **Job Concurrency Overlap (`std.cron.JobOverlapPolicy`, Doc `52_` §20):** Resolves *runtime execution* overlap when a previous job run is still active (`SkipIfRunning | QueueOne | AllowConcurrent`). These two enums live in distinct namespaces (`std.time.OverlapPolicy` vs `std.cron.JobOverlapPolicy`) so there is zero ambiguity.

#### 2.1.1 Canonical Zone A Value Types (`#![no_std]`, Copy, 0 Alloc)

```text
Struct CivilDateTime (repr(C), size = 8 bytes):
  year:   i16    // valid range: 1970..=9999 (proleptic Gregorian)
  month:  u8     // 1..=12
  day:    u8     // 1..=days_in_month(year, month)
  hour:   u8     // 0..=23
  minute: u8     // 0..=59
  second: u8     // 0..=59 (POSIX no-leap-second civil clock)
  _pad:   u8     // MUST be 0 (canonical GFCBOR1 / BLAKE3 padding)

Enum GapPolicy (u8):
  Skip         = 0   // Non-existent civil time produces no execution; advance to next recurrence
  ShiftForward = 1   // Resolve to exact first valid instant after gap (T_next.utc_sec)

Enum OverlapPolicy (u8):
  First        = 0   // Pre-transition offset (earlier UTC instant, e.g., EDT -04:00)
  Second       = 1   // Post-transition offset (later UTC instant, e.g., EST -05:00)

Enum MonthEndPolicy (u8):
  SkipInvalidDate = 0   // Standard cron: Feb 29 only fires in leap years; day 31 skips 30-day months
  ClampToLastDay  = 1   // Financial billing: day 31 -> 30/28/29; Feb 29 -> Feb 28 in non-leap years

Struct Disambiguation (repr(C), size = 4 bytes):
  gap:       GapPolicy
  overlap:   OverlapPolicy
  month_end: MonthEndPolicy
  _pad:      u8          // MUST be 0
```

---

### 2.2 Exact Civil Recurrence Advancement, Leap-Year & Feb-29 Clamping Algorithm

#### 2.2.1 Exact Proleptic Gregorian Calendar Primitives (Zero Loops, Zero Floats)

```text
Algorithm is_leap_year(y: i16) -> bool:
  (y % 4 == 0) && ((y % 100 != 0) || (y % 400 == 0))

Algorithm days_in_month(y: i16, m: u8) -> u8:
  match m {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11              => 30,
    2 => if is_leap_year(y) { 29 } else { 28 },
    _ => unreachable_validated(),
  }

// Howard Hinnant's exact O(1) civil-to-Unix-day algorithm (exact for all 1970..=9999):
Algorithm days_from_civil(y_in: i16, m: u8, d: u8) -> i64:
  y: i64 = (y_in as i64) - if m <= 2 { 1 } else { 0 }
  era: i64 = y.div_euclid(400)
  yoe: i64 = y - era * 400                                    // [0, 399]
  mp: i64 = (m as i64) + if m > 2 { -3 } else { 9 }           // [0, 11] (Mar=0..Feb=11)
  doy: i64 = (153 * mp + 2) / 5 + (d as i64) - 1              // [0, 365]
  doe: i64 = yoe * 365 + yoe / 4 - yoe / 100 + doy            // [0, 146096]
  return era * 146_097 + doe - 719_468                        // 1970-01-01 -> 0

Algorithm civil_to_proleptic_unix_sec(dt: CivilDateTime) -> i64:
  days_from_civil(dt.year, dt.month, dt.day) * 86_400
    + (dt.hour as i64) * 3_600
    + (dt.minute as i64) * 60
    + (dt.second as i64)

Algorithm day_of_week(y: i16, m: u8, d: u8) -> u8:            // 0=Sun..6=Sat
  // 1970-01-01 was Thursday (4)
  (days_from_civil(y, m, d) + 4).rem_euclid(7) as u8
```

#### 2.2.2 Compiled `CivilRecurrence` Bitset Representation & Bounded Next-Civil Search
A `CivilRecurrence` is parsed at `const` time (`civil_cron(...)`) into compact bitsets (24 bytes total):
- `minutes: u64` (bits `0..=59`)
- `hours: u32` (bits `0..=23`)
- `days_of_month: u32` (bits `1..=31`)
- `months: u16` (bits `1..=12`)
- `days_of_week: u8` (bits `0..=6`, `0 = Sunday`)
- `dom_is_wildcard: bool`, `dow_is_wildcard: bool` (implements standard Vixie cron union semantics when both DOM and DOW are restricted, and intersection when either is `*`).

**Exact Feb-29 & Month-End Clamping Rule:**
When evaluating a candidate `(year, month)` with `max_d = days_in_month(year, month)`:
- Under `MonthEndPolicy::SkipInvalidDate`: effective DOM bitmask is `eff_dom = days_of_month & ((1u32 << (max_d + 1)) - 2)`. (Bits `> max_d`, such as bit 29 in a non-leap February or bit 31 in April, are masked off and skipped.)
- Under `MonthEndPolicy::ClampToLastDay`: if any bit `> max_d` is set in `days_of_month`, set bit `max_d` in `eff_dom`:
  ```text
  overflow_mask = days_of_month & !((1u32 << (max_d + 1)) - 1)
  eff_dom = (days_of_month & ((1u32 << (max_d + 1)) - 2))
            | if overflow_mask != 0 { 1u32 << max_d } else { 0 }
  ```
  Example: A monthly billing schedule on day `31` (or yearly on `Feb 29`) with `ClampToLastDay` fires on `2026-02-28`, `2026-04-30`, `2028-02-29`, and never fires twice on the same day because `eff_dom` is a deduplicated bitset!

**Bounded Termination Proof (Gregorian 400-Year Cycle):**
Because the Gregorian calendar repeats its exact `(year_leap_status, day_of_week)` structure every 400 years ($146{,}097$ days $\equiv 0 \pmod 7$), any satisfiable `CivilRecurrence` (including adversarial patterns like "Feb 29 on a Monday", which has a 28-year or 40-year gap across century non-leap years such as `2096 -> 2104`) MUST find its next matching `CivilDateTime` within **at most 400 years** (`<= 400` year jumps, `<= 4,800` month steps). If no match exists within `cursor.year + 400`, the schedule is provably unsatisfiable (`CronErr::InvalidCronExpression`, e.g., `Feb 30` under `SkipInvalidDate`) and rejected statically at `civil_cron` compile time!

---

### 2.3 Exact DST Disambiguation State Machine (`TzDb` Transition Resolution)

#### 2.3.1 Compiled Pinned `TzDb` Representation
The runtime embeds or loads a pinned IANA TZif v2/v3 compiled table (`jiff` / `tzdb` backing wheel) indexed by `TzId`. Each zone entry contains:
- `transitions: &[TzTransition]` strictly sorted by `utc_sec: i64`:
  ```text
  Struct TzTransition (repr(C), size = 16 bytes):
    utc_sec:    i64    // exact UTC instant transition takes effect
    offset_sec: i32    // new UTC offset in seconds (e.g., -18000 for EST, -14400 for EDT)
    is_dst:     bool
    _pad:       [u8; 3]
  ```
- `initial_offset_sec: i32` (offset prior to `transitions[0]`).
- `posix_tail: PosixTzRule` (for years beyond the last precomputed transition, e.g., `> 2038`, dynamically generating transitions using the exact same `TzTransition` struct).

#### 2.3.2 Exact 3-Way Classification & State Machine

Given a nominal `civil_dt: CivilDateTime`, let $C = \text{civil\_to\_proleptic\_unix\_sec}(\text{civil\_dt})$.

A UTC instant $u$ maps to local civil time $C$ under zone transition $T_i$ (active on $[T_i.\text{utc\_sec}, T_{i+1}.\text{utc\_sec})$ with offset $O_i = T_i.\text{offset\_sec}$) **if and only if**:
$$u = C - O_i \quad \land \quad T_i.\text{utc\_sec} \le u < T_{i+1}.\text{utc\_sec}.$$

Because $|\text{offset\_sec}| \le 18 \times 3600 = 64{,}800\text{s}$ (18 hours), at most **two** adjacent intervals $(T_{k-1}, T_k)$ around $C$ can contain $C - O_i$ (or, in extreme 24-hour dateline jumps like `Pacific/Apia` `2011-12-30` where $\Delta O = +86{,}400\text{s}$, a 24-hour gap where zero intervals contain $C - O_i$).

```text
Algorithm resolve_civil_to_utc(
  zone: &CompiledTzZone,
  civil_dt: CivilDateTime,
  disamb: Disambiguation,
) -> DstResolution:
  C: i64 = civil_to_proleptic_unix_sec(civil_dt)

  // 1. Binary search transitions for first index k where transitions[k].utc_sec > C - MAX_OFFSET (86400s).
  //    Scan the bounded window of transitions within [C - 90_000, C + 90_000] (at most 3 entries).
  //    Collect all valid candidate instants u = C - O_i falling in [T_i.utc_sec, T_{i+1}.utc_sec):
  candidates: SmallBuf<i64, 2> = []
  for each interval I_i = ([T_i.utc_sec, T_{i+1}.utc_sec), O_i) in window:
    u = C - (O_i as i64)
    if u >= T_i.utc_sec && u < T_{i+1}.utc_sec:
      candidates.push(u)                     // strictly ascending because T_i.utc_sec is sorted

  // 2. Exact 3-Way DST State Machine:
  match candidates.len() {
    1 => return DstResolution::Unique { utc_sec: candidates[0] },

    2 => {
      // Fall-Back Overlap (ambiguous local time: occurs at candidates[0] < candidates[1])
      match disamb.overlap {
        OverlapPolicy::First  => return DstResolution::ResolvedOverlap {
          utc_sec: candidates[0], which: First,
        },
        OverlapPolicy::Second => return DstResolution::ResolvedOverlap {
          utc_sec: candidates[1], which: Second,
        },
      }
    },

    0 => {
      // Spring-Forward Gap (non-existent local time skipped by transition T_gap where O_after > O_before)
      // Locate the exact gap transition T_gap: the unique transition in window where
      //   T_gap.utc_sec + O_before <= C < T_gap.utc_sec + O_after
      match disamb.gap {
        GapPolicy::Skip => return DstResolution::SkippedGap {
          gap_transition_utc: T_gap.utc_sec,
        },
        GapPolicy::ShiftForward => return DstResolution::ResolvedGapShift {
          // Exact first valid instant after the gap (e.g., 03:00:00 EDT for a 02:00->03:00 gap).
          // Guarantees monotonic non-inversion relative to any recurrence scheduled at 03:00+.
          utc_sec: T_gap.utc_sec,
        },
      }
    },
  }
```

#### 2.3.3 State Machine Diagram & End-to-End `next_fire_time` Loop

```text
                    +-------------------------------------+
                    |  Input: (sched, after_utc: WallTime)|
                    +------------------+------------------+
                                       |
               1. Convert after_utc -> local civil_cursor in sched.tz
               2. Advance civil_cursor = next_civil_match(recurrence, civil_cursor, month_end)
                                       |
                                       v
                    +-------------------------------------+
                    |  resolve_civil_to_utc(zone,         |
                    |    civil_cursor, sched.disamb)      |
                    +--+---------------+---------------+--+
                       |               |               |
         [1 candidate] | [0 candidates]| [2 candidates]|
         (Normal Day)  | (Spring Gap)  | (Fall Overlap)|
                       v               v               v
                  +---------+    +-----------+   +------------+
                  | Unique  |    | GapPolicy |   |OverlapPol. |
                  | u = c0  |    +-----+-----+   +-----+------+
                  +----+----+      /       \       /       \
                       |       Skip     ShiftFwd First   Second
                       |        |          |       |       |
                       |        v          v       v       v
                       |   [Loop back   u=T_gap  u=c0    u=c1
                       |    to step 2]    |       |       |
                       +------------------+-------+-------+
                                          |
                                          v
                       +-----------------------------------+
                       | Guard: u > after_utc ?            |
                       |  - YES -> Emit (u, civil_cursor,  |
                       |           occurrence_id)          |
                       |  - NO  -> Loop back to step 2     |
                       |    (handles after_utc inside 1st  |
                       |     pass of Fall Overlap with     |
                       |     OverlapPolicy::First!)        |
                       +-----------------------------------+
```

#### 2.3.4 Normative Edge-Case Walkthrough Matrix

| Scenario | Zone & Civil Time | Offset Transition | Policy | Resolved UTC Instant |
| :--- | :--- | :---: | :---: | :--- |
| **Spring-Forward Gap** | `America/New_York` `2026-03-08 02:30` | `-05:00 -> -04:00` at `07:00Z` | `GapPolicy::Skip` | Skipped; advances to `2026-03-09 02:30 EDT` (`06:30Z`) |
| **Spring-Forward Gap** | `America/New_York` `2026-03-08 02:30` | `-05:00 -> -04:00` at `07:00Z` | `GapPolicy::ShiftForward` | `2026-03-08T07:00:00Z` (`03:00:00 EDT`) |
| **Fall-Back Overlap** | `America/New_York` `2026-11-01 01:30` | `-04:00 -> -05:00` at `06:00Z` | `OverlapPolicy::First` | `2026-11-01T05:30:00Z` (`01:30:00 EDT`) |
| **Fall-Back Overlap** | `America/New_York` `2026-11-01 01:30` | `-04:00 -> -05:00` at `06:00Z` | `OverlapPolicy::Second` | `2026-11-01T06:30:00Z` (`01:30:00 EST`) |
| **30-Min DST Shift** | `Australia/Lord_Howe` `2026-10-04 02:15` | `+10:30 -> +11:00` at `15:30Z` (Oct 3) | `GapPolicy::ShiftForward` | `2026-10-03T15:30:00Z` (`02:30:00 +11:00`) |
| **24-Hour Dateline Skip** | `Pacific/Apia` `2011-12-30 12:00` | `-10:00 -> +14:00` at `10:00Z` | `GapPolicy::Skip` | Skipped; advances to `2011-12-31 12:00 +14:00` |
| **Non-Leap Feb 29** | `UTC` / `Europe/London` `2026-02-29 09:00` | — | `ClampToLastDay` | `2026-02-28 09:00 GMT` (`2026-02-28T09:00:00Z`) |

---

### 2.4 Pinned IANA `TzDb` Version Hashing & Deterministic `occurrence_id`

#### 2.4.1 Pinned `TzDb` Integrity Hash (`gift.lock` & `GFTREC01`)
Every Gift workspace pins an exact IANA Time Zone Database release (e.g., `tzdb_ver = "2026a"`) in `gift.lock`. The canonical `tzdb_digest` is computed over the sorted `(zone_name, tzif_bytes)` table:
```text
tzdb_digest = BLAKE3(
  "GIFT:TZDB:V1\0"
  || len_u32_le(tzdb_ver) || utf8(tzdb_ver)
  || u32_le(zone_count)
  || for (name, tzif) in sorted_by_utf8(zones):
       len_u32_le(name) || utf8(name) || len_u32_le(tzif) || tzif
)
```
During distributed execution and `SimRuntime` 13-month virtual-calendar DST (`Doc 51_`), all nodes verify `node.tzdb_digest == lock.tzdb_digest` at startup, preventing silent cross-node firing divergence after OS `tzdata` updates.

#### 2.4.2 Deterministic `BLAKE3(schedule_id, tzdb_ver, civil_dt)` Occurrence ID
Every scheduled firing mints a unique, collision-resistant 32-byte `Digest32` idempotency key used for Compare-And-Swap (`CronErr::OccurrenceCasConflict`) in `std.cron` and `with Db.tx(idempotency:)`:

```text
Algorithm compute_occurrence_id(
  schedule_id: &str,          // UTF-8, length <= 64
  tzdb_ver:    &str,          // pinned IANA version, e.g. "2026a"
  tz_id:       &str,          // canonical IANA zone, e.g. "America/New_York"
  civil_dt:    CivilDateTime, // nominal civil timestamp BEFORE DST shift
  disamb:      Disambiguation,
) -> Digest32:
  hasher = BLAKE3::new()
  hasher.update(b"GIFT:CRON:OCC:V1\0")
  hasher.update(&(schedule_id.len() as u32).to_le_bytes())
  hasher.update(schedule_id.as_bytes())
  hasher.update(&(tzdb_ver.len() as u32).to_le_bytes())
  hasher.update(tzdb_ver.as_bytes())
  hasher.update(&(tz_id.len() as u32).to_le_bytes())
  hasher.update(tz_id.as_bytes())
  // Canonical 8-byte big-endian CivilDateTime encoding:
  hasher.update(&civil_dt.year.to_be_bytes())
  hasher.update(&[
    civil_dt.month, civil_dt.day, civil_dt.hour,
    civil_dt.minute, civil_dt.second, 0u8,
  ])
  hasher.update(&[disamb.gap as u8, disamb.overlap as u8, disamb.month_end as u8])
  return hasher.finalize()
```

**Security & Determinism Properties:**
1. **Length-Prefixed Domain Separation:** Prefixing every variable-length string with its `u32` byte length prevents concatenation collisions (e.g., `("ab", "c")` vs `("a", "bc")`).
2. **Nominal Civil Anchoring:** Hashing the *nominal* `civil_dt` (not the shifted wall-clock instant) guarantees that a `ShiftForward` job originally scheduled for `02:30` and a separate job scheduled for `03:00` receive **distinct** `occurrence_id`s even though both fire at `03:00:00 EDT`.
3. **Zero-Drift Replay:** Under a pinned `tzdb_ver`, `Rust-0`, `gift-vm`, and `SimRuntime` produce bit-for-bit identical `Digest32` keys.

---

## Part 3: Unicode 16.0.0 Security Pipeline & Zero-ReDoS `StaticDfa`

### 3.1 Exact `TaintGate` Ingress Pipeline (Unicode 16.0.0)

All external text crosses from `Untrusted<BoundedBytes<N>>` / `Untrusted<Text>` into `Verified<Str<N>>` / `Safe<*>` exclusively through the **4-Stage `TaintGate` Ingress Pipeline** (`E-SEC-UNTRUSTED-SINK` if bypassed). The Unicode version is pinned to **Unicode 16.0.0** (`gift-unicode-data`, recorded in `gift.lock` and `GFC1` header `unicode_ver = "16.0.0"`).

```text
Untrusted<Bytes>
   │
   ▼  [Stage 0: Strict RFC 3629 UTF-8 Validation DFA]  ──(invalid)──> TextErr::InvalidUtf8
Valid UTF-8
   │
   ▼  [Stage 1: UAX #15 Stream-Safe Combining-Flood Pre-Filter (<= 30 non-starters)]
   │                                                   ──(> 30)────> E-GATE-COMBINING-FLOOD / TextErr::CapacityExceeded
   ▼  [Stage 2: Unicode 16.0.0 NFC / NFKC Normalization + Post-Norm Byte Cap]
   │                                                   ──(> max)───> TextErr::CapacityExceeded
Normalized UTF-8
   │
   ▼  [Stage 3: UTS #39 Bidi / Default_Ignorable / Confusable & Script Filter]
   │                                                   ──(bidi)────> E-LEX-UNICODE-BIDI / TextErr::BidiOverrideDetected
   │                                                   ──(spoof)───> TextErr::ConfusableDetected
   ▼
Verified<Str<N>> / Safe<Sink> (and optional ConfusableSkeleton digest)
```

#### 3.1.1 Stage 0 — Exact Strict RFC 3629 UTF-8 Validation DFA (`#![no_std]`, 0 `unsafe`, $O(n)$)
Rejects overlong sequences (`0xC0..=0xC1`, `0xE0 0x80..0x9F`, `0xF0 0x80..0x8F`), UTF-16 surrogates (`0xED 0xA0..0xBF`, `U+D800..=U+DFFF`), and out-of-range scalars (`> U+10FFFF`, `0xF4 0x90..0xBF`, `0xF5..=0xFF`).

Using the canonical 9-state byte-class DFA (`STATE_ACCEPT = 0`, `STATE_REJECT = 1`, continuation states `2..=8`):

| State | Meaning | Valid Next Byte Ranges | Next State |
| :---: | :--- | :--- | :---: |
| `0` | `ACCEPT` (scalar boundary) | `0x00..=0x7F` (ASCII) | `0` |
| | | `0xC2..=0xDF` (2-byte lead) | `2` |
| | | `0xE0` (3-byte lead, no overlong) | `3` |
| | | `0xE1..=0xEC`, `0xEE..=0xEF` (3-byte lead) | `4` |
| | | `0xED` (3-byte lead, no surrogate) | `5` |
| | | `0xF0` (4-byte lead, no overlong) | `6` |
| | | `0xF1..=0xF3` (4-byte lead) | `7` |
| | | `0xF4` (4-byte lead, $\le$ `U+10FFFF`) | `8` |
| `2` | Need 1 continuation | `0x80..=0xBF` | `0` |
| `3` | After `0xE0` | `0xA0..=0xBF` | `2` |
| `4` | Need 2 continuations | `0x80..=0xBF` | `2` |
| `5` | After `0xED` | `0x80..=0x9F` (blocks `U+D800..U+DFFF`) | `2` |
| `6` | After `0xF0` | `0x90..=0xBF` | `4` |
| `7` | Need 3 continuations | `0x80..=0xBF` | `4` |
| `8` | After `0xF4` | `0x80..=0x8F` (blocks `> U+10FFFF`) | `4` |
| Any | All other bytes | — | `1` (`REJECT`) |

**Validity Criterion:** Input is valid UTF-8 iff `final_state == 0`. Every byte executes exactly 2 table lookups; zero branches on multi-byte decoding, 100% identical in `Rust-0` and `gift-vm`.

#### 3.1.2 Stage 1 & Stage 2 — UAX #15 Stream-Safe Normalization & Bomb Defense (Unicode 16.0.0)
1. **ASCII & NFC Quick-Check Fast Path:** While scanning scalars, if every byte `< 0x80` (pure ASCII), `NFC` and `NFKC` are the identity function in $O(n)$ with zero table lookups. For non-ASCII, if `NFC_QC(cp) == Yes && CCC(cp) == 0`, emit directly without buffering.
2. **Stream-Safe Combining-Mark Limit (`<= 30` Non-Starters):**
   - Maintain `non_starter_count: u8` reset to `0` on every starter (`CCC(cp) == 0`).
   - Upon decomposing a scalar (using Unicode 16.0.0 `NFD` for `NFC`, or `NFKD` for `NFKC`), increment `non_starter_count` for each emitted scalar with `CCC != 0`.
   - If `non_starter_count > 30`: **immediately abort** with `E-GATE-COMBINING-FLOOD` (`TextErr::CapacityExceeded`).
   - **Consequence:** Canonical Ordering (stable insertion sort by `CCC`) runs on a fixed stack buffer of at most **31 scalars** (`124 bytes`), bounding sort work to $\le 30 \cdot 29 / 2 = 435$ comparisons per starter — strictly **$O(n)$ total time and $O(1)$ scratch memory**, eliminating quadratic combining-mark DoS.
3. **Canonical Composition:**
   - Algorithmic Hangul composition (`LBase = 0x1100`, `VBase = 0x1161`, `TBase = 0x11A7`, `SBase = 0xAC00`, `LCount = 19`, `VCount = 21`, `TCount = 28`) in $O(1)$ integer math.
   - General primary composite lookup via binary search over sorted static Unicode 16.0.0 `(starter: u32, combining: u32) -> composite: u32` table (pre-filtered by `Full_Composition_Exclusion`).
4. **Post-Normalization `max_output_bytes` Enforcement:**
   - Checked on **every** emitted UTF-8 byte during normalization, NOT merely on input length.
   - Defeats NFKC expansion bombs such as `U+FDFA` (3 input UTF-8 bytes expanding to 33 output UTF-8 bytes, 11× amplification): the output buffer aborts cleanly at `max_output_bytes` with `TextErr::CapacityExceeded` before allocating or writing past the bound.

#### 3.1.3 Stage 3 — UTS #39 Bidi, Invisible & Confusable Filter (`E-LEX-UNICODE-BIDI`)

**1. Banned Bidi Control Set (Trojan Source / CVE-2021-42574):**
The exact 12 Unicode Bidirectional formatting codepoints are unconditionally banned in `.gift` source code and comments (`P0.0` lexer emits `E-LEX-UNICODE-BIDI` with `MachineApplicable` patch to `\u{...}` inside string literals) and rejected/stripped at `TaintGate` (`TextErr::BidiOverrideDetected`):

| Codepoint(s) | Name | Abbrev | Action (`P0.0` Lexer) | Action (`TaintGate`) |
| :---: | :--- | :---: | :--- | :--- |
| `U+202A..=U+202E` | LRE, RLE, PDF, LRO, RLO | Bidi Embeddings/Overrides | `E-LEX-UNICODE-BIDI` | Reject (`BidiOverrideDetected`) |
| `U+2066..=U+2069` | LRI, RLI, FSI, PDI | Bidi Isolates | `E-LEX-UNICODE-BIDI` | Reject (`BidiOverrideDetected`) |
| `U+200E..=U+200F` | Left-to-Right / Right-to-Left Mark | LRM, RLM | `E-LEX-UNICODE-BIDI` | Reject (`BidiOverrideDetected`) |
| `U+061C` | Arabic Letter Mark | ALM | `E-LEX-UNICODE-BIDI` | Reject (`BidiOverrideDetected`) |

*(Note: For explicit prose-display sanitizers configured with `BidiMode::Strip`, Stage 3 drops these 12 scalars rather than failing; all security-sensitive sinks default to `BidiMode::Reject`.)*

**2. UTS #39 `ConfusableSkeleton` & Single-Script Restriction:**
For `Safe<Identifier>` and `Safe<Username>` (`ConfusablePolicy::RejectMixedScript`):
- Reject all `Default_Ignorable_Code_Point` scalars (`U+200B..=U+200D`, `U+00AD`, `U+FEFF`, `U+2060..=U+2064`, Variation Selectors `U+FE00..=U+FE0F`, `U+E0100..=U+E01EF`).
- Reject all C0/C1 control characters (`U+0000..=U+001F`, `U+007F..=U+009F`) and Unicode Noncharacters (`U+FDD0..=U+FDEF`, `*FFFE`, `*FFFF`).
- Compute `Script_Extensions(cp)` set intersection across all non-`Common`/non-`Inherited` scalars; reject mixed-script homoglyph combinations (e.g., Cyrillic `а` `U+0430` + Latin `dmin`) with `TextErr::ConfusableDetected`.
- Compute canonical `ConfusableSkeleton(X)` per UTS #39 §4:
  $$\mathrm{skeleton}(X) = \mathrm{NFD}\big(\mathrm{map\_confusable\_prototypes}(\mathrm{NFD}(X))\big)$$
  using Unicode 16.0.0 `confusables.txt` 2-level Trie tables, returning `BLAKE3("GIFT:UTS39:SKEL:V1\0" || skeleton_utf8)` for uniqueness-index deduplication.

**3. Per-Sink `TaintGate` Matrix & Zone A Handoff:**

| Sink Wrapper Type | Norm Form | Bidi / Controls | Script / Allowlist | Zone A Handoff Type |
| :--- | :---: | :--- | :--- | :--- |
| `PolicyVerified<Text>` | `NFC` | Reject Bidi + C0/C1 (allow `\t\n\r`) + NUL | Any valid Unicode 16.0.0 | `NfcBoundedStr<N>` |
| `Safe<Identifier>` / `Safe<Username>` | `NFKC` | Reject Bidi + `Default_Ignorable` + C0/C1 | UTS #39 Single-Script + `ConfusableSkeleton` | `NfcBoundedStr<N>` |
| `Safe<SqlIdent>` | ASCII | Reject all non-ASCII | `^[A-Za-z_][A-Za-z0-9_]*$` | `AsciiBoundedStr<N>` |
| `Safe<FilePath>` | ASCII | Reject NUL, `/`, `\`, `..` | `^[A-Za-z0-9._-]+$` | `AsciiBoundedStr<N>` |
| `Safe<HttpUrl>` | UTS #46 | Reject Bidi + controls | IDNA2008 Punycode + percent-encode + SSRF IP block | `AsciiBoundedStr<N>` |
| `Safe<HtmlText>` | `NFC` | Reject Bidi + controls | Entity-escape `& < > " '` | `NfcBoundedStr<N>` |

---

### 3.2 Exact Compile-Time Regex -> Thompson NFA -> Subset-Construction `StaticDfa`

Gift v1.0 **permanently eliminates ReDoS (Regular Expression Denial of Service)** in both Zone A and Zone B by banning backtracking engines (`E-REGEX-NONREGULAR-FEATURE`, Wall 2 `Cargo.lock` ban on `fancy-regex`/`pcre2`/`onig`) and compiling Zone A `compile_dfa` (`P3.75 const` / `P7`) into a flat, minimized `.rodata` **`StaticDfa`** with guaranteed strict $O(n)$ matching.

#### 3.2.1 Supported Regular Subset & Static Rejections

| Feature Class | Examples | Verdict | Diagnostic |
| :--- | :--- | :---: | :--- |
| **Pure Regular Core** | Literals, `[a-z0-9_]`, `[^...]`, `.`, `ab`, `a\|b`, `a*`, `a+`, `a?`, `a{m,n}`, `(?:...)`, `\A`, `\z` | **Allowed** | — |
| **Non-Regular Backtracking** | Backreferences `\1`, lookaround `(?=...)`/`(?<!...)`, atomic `(?>...)`, possessive `a++`, recursion `(?R)` | **Rejected** | `E-REGEX-NONREGULAR-FEATURE` |
| **Untrusted Dynamic Pattern** | `compile_dfa(untrusted_input)` | **Rejected** | `E-TYP-UNTRUSTED-REGEX` |
| **Unanchored `TaintGate` / `verify()`** | Pattern missing full-match anchor `\A...\z` | **Rejected** | `E-REGEX-UNANCHORED-VERIFY` |

#### 3.2.2 Class 2 Compile-Time Budgets (`gift.toml [limits.regex]`)

Per Constitution Law L09, all regex compilation ceilings are **Class 2 Configurable Policies** in `gift.toml [limits.regex]` (never hidden magic numbers):

| Key in `gift.toml [limits.regex]` | Default (Zone A `StaticDfa`) | Default (Zone B `Regex`) | Violation Diagnostic |
| :--- | :---: | :---: | :--- |
| `max_pattern_bytes` | `4_096` (`Str<128>` on `compile_dfa` default) | `4_096` | `TextErr::RegexCompileError` |
| `max_repetition_bound` | `1_000` | `1_000` | `TextErr::RegexCompileError` |
| `max_total_repetition_expansion` | `10_000` | `10_000` | `TextErr::RegexCompileError` |
| `max_nfa_states` | `32_768` | `32_768` | `TextErr::RegexCompileError` |
| **`max_dfa_states`** | **`512`** | `2 MiB` lazy cache (PikeVM fallback) | `E-REGEX-ZONE-A-DFA-TOO-LARGE` |
| `max_dfa_table_bytes` | `16_384` (16 KiB `.rodata`) | `2_097_152` (2 MiB) | `E-REGEX-ZONE-A-DFA-TOO-LARGE` |

#### 3.2.3 Exact 4-Phase Compile-Time Pipeline (`P3.75 const` / `P7`)

##### Phase 1: AST -> UTF-8 Byte-Level Thompson NFA
1. Parse pattern into regular AST; expand bounded repetitions `e{m,n}` strictly tracking `total_expansion <= max_total_repetition_expansion`.
2. Lower Unicode scalar ranges `[c_lo..=c_hi]` into exact **1-to-4-byte UTF-8 sequence automata** (partitioning scalar ranges across UTF-8 byte-length boundaries `U+007F`, `U+07FF`, `U+FFFF` and surrogate gap `U+D800..=U+DFFF`) so every NFA transition is either `Epsilon` or a byte range `[b_lo..=b_hi] ⊆ [0x00..=0xFF]`.
3. Construct Thompson NFA with at most `2` outgoing epsilon edges per state, enforcing `nfa.states.len() <= [limits.regex].max_nfa_states`.

##### Phase 2: Byte-Equivalence Class Compression (`byte_to_class: [u8; 256]`)
Compute the coarsest partition of `0x00..=0xFF` such that all bytes in the same equivalence class trigger identical transitions across all NFA states:
```text
Algorithm compute_byte_classes(nfa: &ThompsonNfa) -> ([u8; 256], u16):
  // Mark partition boundaries: byte b starts a new class if any NFA range [lo..=hi]
  // has lo == b or (hi < 255 && hi + 1 == b).
  boundaries: [bool; 256] = [false; 256]
  boundaries[0] = true
  for each byte-range transition [lo..=hi] in nfa:
    boundaries[lo as usize] = true
    if hi < 255:
      boundaries[(hi as usize) + 1] = true
  // Assign contiguous class IDs 0..K (K <= 256; typical ASCII/URL regex has K = 6..24):
  byte_to_class: [u8; 256] = [0; 256]
  cls: u16 = 0
  for b in 0..256:
    if b > 0 && boundaries[b]: cls += 1
    byte_to_class[b] = cls as u8
  return (byte_to_class, cls + 1)            // K = cls + 1
```
This compresses every DFA state row from `256 × 2 = 512` bytes down to `K × 2` bytes (typically `12..48` bytes — a **10×–40× `.rodata` reduction**).

##### Phase 3: Deterministic Subset Construction (Powerset) with Eager `max_dfa_states` Guard
```text
Algorithm subset_construction(
  nfa: &ThompsonNfa,
  byte_to_class: &[u8; 256],
  num_classes: u16,
  max_dfa_states: u16,                       // from gift.toml [limits.regex].max_dfa_states
) -> Result<RawDfa, RegexCompileError>:
  // Representative byte for each equivalence class c in 0..num_classes:
  rep_byte[c] = smallest b in 0..256 with byte_to_class[b] == c

  // State 0 is permanently reserved as STATE_DEAD (empty NFA subset):
  dfa_states: Vec<BitSet> = [BitSet::empty()]
  state_map: BTreeMap<BitSet, u16> = { BitSet::empty() => 0 }
  transitions: Vec<u16> = vec![0; num_classes as usize]  // DEAD loops to DEAD on all classes

  start_set = epsilon_closure(nfa, { nfa.start })
  start_id = intern_state(start_set, &mut dfa_states, &mut state_map, max_dfa_states)?
  worklist: VecDeque<u16> = [start_id]

  while let Some(sid) = worklist.pop_front():
    // Guarantee row exists for sid
    for c in 0..num_classes:
      b = rep_byte[c]
      moved = nfa_move(&dfa_states[sid], b)
      next_set = epsilon_closure(nfa, moved)
      if next_set.is_empty():
        next_id = 0                          // STATE_DEAD
      else:
        is_new = !state_map.contains_key(&next_set)
        // EAGER CAP CHECK: aborts immediately if |Q| exceeds max_dfa_states!
        next_id = intern_state(next_set, &mut dfa_states, &mut state_map, max_dfa_states)?
        if is_new:
          worklist.push_back(next_id)
      transitions[sid * num_classes + c] = next_id

  return Ok(RawDfa { states: dfa_states, start_id, num_classes, transitions })
```

**Compile-Time Anti-Blowup Guarantee:** Because `intern_state` checks `dfa_states.len() >= max_dfa_states` **before** pushing to `worklist`, adversarial exponential-powerset patterns like `.*[01]{30}` abort in $< 1\text{ ms}$ at state `513` with `E-REGEX-ZONE-A-DFA-TOO-LARGE`, recommending Zone B `std.text.Regex` (lazy-DFA + PikeVM).

##### Phase 4: Hopcroft Minimization, Accept-State Canonicalization & Zero-Z3 SAT Check
1. **Hopcroft Minimization ($O(K \cdot |Q| \log |Q|)$):** Partition `Q` into initial blocks `{Accepting, NonAccepting}` (keeping `STATE_DEAD = 0` in `NonAccepting`); refine partitions deterministically in ascending `(block_id, class_id)` order until fixed point.
2. **Canonical State Renumbering:**
   - `0` = `STATE_DEAD` (non-accepting sink).
   - `1 .. first_accept - 1` = remaining non-accepting states (in BFS order from `start_state`).
   - `first_accept .. num_states - 1` = all accepting states (contiguous!).
   - **Consequence:** Testing acceptance at runtime is a single branchless comparison `state >= header.first_accept` (zero bitset lookup).
3. **Table Size Cap Check:** Verify `(num_states as usize) * (num_classes as usize) * 2 + 268 <= [limits.regex].max_dfa_table_bytes`.
4. **Zero-Z3 `SAT(spec) && SAT(!spec)` Sanity Check:** Run $O(|Q| \cdot K)$ BFS from `start_state` to verify the language is neither empty (dead pattern) nor universal (always-true pattern in `verify()`).

#### 3.2.4 Exact `.rodata` Flat Binary Layout (`GFPLG1 DFAS` Section & AOT `Rust-0`)

```text
Struct StaticDfaHeader (repr(C, align(4)), size = 12 bytes + 256 bytes = 268 bytes):
  num_states:    u16     // total minimized states (1..=max_dfa_states)
  num_classes:   u16     // K byte equivalence classes (1..=256)
  start_state:   u16     // initial state ID (0..num_states)
  first_accept:  u16     // accepting states are [first_accept..num_states)
  flags:         u16     // bit 0: ANCHORED_FULL, bit 1: CONSTANT_TIME_NO_EARLY_EXIT
  _reserved:     u16     // MUST be 0
  byte_to_class: [u8; 256]

Followed immediately by flat transition table (little-endian u16 in GFPLG1):
  transitions:   [u16; num_states * num_classes]
```

#### 3.2.5 Exact Zone A & `gift-vm` Runtime Kernel (`dfa_is_match`)

```text
Algorithm dfa_is_match(dfa: &StaticDfaView, input: &[u8]) -> bool:
  state: u16 = dfa.start_state
  num_classes: usize = dfa.num_classes as usize
  early_exit: bool = (dfa.flags & FLAG_CONSTANT_TIME) == 0

  for &b in input:
    cls: usize = dfa.byte_to_class[b as usize] as usize
    // Proven in-bounds at load/compile time: state < num_states && cls < num_classes
    idx: usize = (state as usize) * num_classes + cls
    state = dfa.transitions[idx]
    if early_exit && state == 0:             // STATE_DEAD fast exit
      return false

  return state >= dfa.first_accept
```

**Theorem 3.1 (Strict $O(n)$ Time, Zero-ReDoS, Zero-Alloc, Bounded-Stack Proof):**
- **Time Complexity:** For any input of length $n = \text{input.len\_bytes()}$, the loop executes at most $n$ iterations, each performing exactly 2 array reads, 1 multiply-add, and 1 comparison. Worst-case time is strictly $\Theta(n)$ — completely independent of regex structure, alternation depth, or repetition nesting.
- **Space Complexity:** `0` heap bytes; stack frame $\le 32$ bytes (`state`, `num_classes`, `cls`, `idx`, slice pointer+len).
- **`gift-vm` Deterministic Fuel (`WCF_upper`):** `fuel(dfa_is_match, input) = 2 + 2 * input.len_bytes()`. For Zone A `Str<N>`, static `WCF_upper = 2 + 2 * N`, guaranteeing zero mid-step `OutOfFuel` traps.
- **Zone B Parity:** For patterns exceeding `[limits.regex].max_dfa_states`, Zone B `std.text.Regex` uses `regex-automata` lazy-DFA capped at `max_dfa_cache_bytes = 2 MiB` with automatic deterministic PikeVM fallback (`O(|Q_NFA| * n)` worst-case), maintaining 100% ReDoS immunity across all zones. $\blacksquare$

---

## Part 4: Cross-Backend Resource Budgets, Golden Parity Vectors & Constitution Sign-Off

### 4.1 Stack Frame & `GFVM1` Fuel Budget Matrix (`gift-core-axioms::kernels`)

| Kernel Operation | Zone | Max Stack Frame | Heap Alloc | `GFVM1` Fuel Cost | Wall 2 Shared? |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `i256_checked_add` / `sub` / `neg` | A/B/C | `<= 64 B` | `0 B` | `2` | **Yes** (`0x06 Farkas`) |
| `i256_mul_i128_exact` / `checked_mul` | A/B/C | `<= 128 B` | `0 B` | `4` | **Yes** (`0x06`, `0x08`) |
| `u512_div_rem_knuth_d` / `i256_div_rem_euclid` | A/B/C | `<= 256 B` | `0 B` | `8` | **Yes** (`0x08 EuclidScale`) |
| `dec_mul_quantize` / `dec_div_quantize` / `fx_convert` | A/B/C | `<= 384 B` | `0 B` | `8` | **Yes** (`0x08 EuclidScale`) |
| `days_from_civil` / `resolve_civil_to_utc` | A/B/C | `<= 192 B` | `0 B` | `4 + 2*log2(|T|)` | N/A |
| `utf8_validate_dfa` | A/B/C | `<= 32 B` | `0 B` | `2 + input.len()` | N/A |
| `sanitize_unicode` (NFC/NFKC + UTS #39) | B/C | `<= 512 B` | Bounded `Text` | `4 + 4*input.len()` | N/A |
| `dfa_is_match` (`StaticDfa`) | A/B/C | `<= 32 B` | `0 B` | `2 + 2*input.len()` | N/A |

### 4.2 Normative Golden Test Vectors (Path A `Rust-0` vs Path C `gift-vm` vs Wall 2)

Every implementation MUST pass all 8 adversarial golden vectors with bit-exact equality before CI merges:

1. **`I256` `MIN` / `-1` Guard:** `i256_div_rem_euclid(I256::MIN, I256::NEG_ONE) == None` (overflow trap, zero UB); `i256_unsigned_abs(I256::MIN) == U256([0, 0, 0, 1 << 63])`.
2. **Knuth-D Step D6 Add-Back Vector:** `u = [0, 0, 0xFFFF_FFFF_FFFF_FFFE, 0x7FFF_FFFF_FFFF_FFFF]` divided by `v = [1, 0xFFFF_FFFF_FFFF_FFFF, 0x7FFF_FFFF_FFFF_FFFF, 0]` — explicitly forces Step D4 borrow and Step D6 add-back, asserting `q * v + r == u && r < v`.
3. **`i128::MIN × i128::MIN` Lossless Product:** `i256_mul_i128_exact(i128::MIN, i128::MIN) == I256([0, 0, 0, 0x4000_0000_0000_0000])` ($+2^{254}$, exact, zero overflow).
4. **`FxQuote.convert` `0x08 EuclidScale` Tie Conservation:** `sold = 100.01 USD` ($q_{\text{src}} = 10{,}001$, $S=2$), `rate = 0.92500000` ($r = 92{,}500{,}000$, $S=8$), `Dst = EUR` ($S=2$, $k=8$): exact product $925{,}092{,}500{,}000 = 9{,}251 \cdot 10^8 + (-7{,}500{,}000)$ (`HalfEven` -> `92.51 EUR`, $\rho = -7{,}500{,}000$, $|\rho| < 5 \cdot 10^7$); and exact tie `sold = 1.00 USD`, `rate = 0.92500000` -> product $9{,}250{,}000{,}000 = 92 \cdot 10^8 + 5 \cdot 10^7$ (`HalfEven` -> `0.92 EUR` even, `HalfUp` -> `0.93 EUR`).
5. **DST Spring-Forward & Fall-Back Vectors:** `America/New_York` `2026-03-08 02:30` (`Skip` vs `ShiftForward -> 07:00Z`) and `2026-11-01 01:30` (`First -> 05:30Z` vs `Second -> 06:30Z`) with identical `occurrence_id` under pinned `tzdb_ver = "2026a"`.
6. **UTF-8 Surrogate & Overlong Rejection:** `[0xED, 0xA0, 0x80]` (`U+D800`) and `[0xC0, 0xAF]` (overlong `/`) MUST return `TextErr::InvalidUtf8`.
7. **Unicode 16.0.0 Bomb & Trojan Source Defense:** `U+FDFA` repeated 20× into `Str<64>` under `NFKC` MUST abort with `TextErr::CapacityExceeded`; `'a'` + 31 × `U+0301` MUST abort with `E-GATE-COMBINING-FLOOD`; `"admin\u{202E}txt"` MUST reject with `E-LEX-UNICODE-BIDI` / `TextErr::BidiOverrideDetected`.
8. **Zero-ReDoS `StaticDfa` Blowup Guard:** `(a+)+$` compiles to a **3-state** minimized `StaticDfa` matching `"a".repeat(100_000) + "!"` in $< 0.2\text{ ms}$ ($O(n)$); `.*[01]{30}` aborts at compile time at state `513` with `E-REGEX-ZONE-A-DFA-TOO-LARGE`.

### 4.3 25-Law Supreme Audit Constitution Sign-Off (Milestone 38 — Doc `61_`)

- **L02 (Pure Design Only):** Zero Rust implementation files written; pure bit-level algorithmic specification.
- **L09 (Zero Magic Numbers):** All mathematical constants are Class 1 physical/mathematical laws; all regex/DFA budgets (`max_dfa_states`, `max_nfa_states`, `max_pattern_bytes`, `max_dfa_cache_bytes`) are Class 2 `gift.toml [limits.regex]` policies.
- **L12 (`+0` Wall 2 TCB Bloat):** `0x08 EuclidScale` and `I256` reuse the exact existing Wall 2 `{syn, sha2}` kernel with `+0` new opcodes and `+0` external crates.
- **L14 (3-Zone Isolation):** Zone A kernels are 100% `#![no_std]`, `#![forbid(unsafe_code)]`, `0` heap alloc, and `<= 384 B` stack; `TaintGate` enforces Mode 3 `Untrusted -> Verified` boundaries.
- **L20 (Financial Exactness):** Zero hardware floats; single-rounding `I256`/`U512` `Decimal<S>` across $[0, 38]^3$; exact `FxQuote.convert` remainder conservation.
- **L25 (100% Zero-Drift SSOT):** Synchronized with Doc `40_` (`0x08 EuclidScale`), Doc `44_` (`E-LEX-UNICODE-BIDI`, `E-EFF-CRON-UTC-RECURRENCE`, `E-SEC-UNTRUSTED-SINK`), Doc `52_` (`std.num`, `std.money`, `std.text`, `std.cron`), and Doc `53_` (`GFVM-2`/`GFVM-3`).
