-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DataAndTooling) @axis(DeterminismAndNumerics)
/-!
# Gift 08: `TotalF64` Total Order & Eq-Ord-Hash Coherence, `Decimal<S>` Exact Ledger Conservation,
# and `Z^7` SI Dimensional Vector Algebra (Gift Doc 101)

Pure Lean 4.36.0 core formalization (zero Mathlib, zero `sorry`, zero custom `axiom`).
-/

namespace Gift08

/-!
===============================================================================
Part 1: `TotalF64` Canonical Bit-Level Representation, Total Order, &
        Eq-Ord-Hash Coherence
===============================================================================
-/

/-- IEEE-754 binary64 sign bit mask (`bit 63`). -/
def SIGN_MASK : UInt64 := 0x8000000000000000

/-- IEEE-754 binary64 all-ones mask (`2^64 - 1`). -/
def ALL_ONES : UInt64 := 0xFFFFFFFFFFFFFFFF

/-- IEEE-754 binary64 exponent mask (`bits 62..52`). -/
def EXP_MASK : UInt64 := 0x7FF0000000000000

/-- IEEE-754 binary64 significand/fraction mask (`bits 51..0`). -/
def FRAC_MASK : UInt64 := 0x000FFFFFFFFFFFFF

/-- IEEE-754 binary64 negative zero (`-0.0`). -/
def NEG_ZERO : UInt64 := 0x8000000000000000

/-- IEEE-754 binary64 positive zero (`+0.0`). -/
def POS_ZERO : UInt64 := 0x0000000000000000

/-- Gift canonical quiet NaN (`+qNaN`, quiet bit set, payload 0). -/
def CANON_QNAN : UInt64 := 0x7FF8000000000000

/-- Predicate detecting any IEEE-754 binary64 NaN (signaling or quiet, either sign). -/
def isNaN (bits : UInt64) : Bool :=
  (bits &&& EXP_MASK == EXP_MASK) && (bits &&& FRAC_MASK != 0)

/-- Gift canonicalization: collapses all NaNs to `CANON_QNAN` and `-0.0` to `+0.0`. -/
def canonicalize (bits : UInt64) : UInt64 :=
  if isNaN bits then CANON_QNAN
  else if bits == NEG_ZERO then POS_ZERO
  else bits

theorem isNaN_canon_qnan : isNaN CANON_QNAN = true := rfl
theorem isNaN_pos_zero : isNaN POS_ZERO = false := rfl
theorem isNaN_neg_zero : isNaN NEG_ZERO = false := rfl

theorem canonicalize_idempotent (b : UInt64) :
    canonicalize (canonicalize b) = canonicalize b := by
  unfold canonicalize
  split
  · rfl
  · split
    · rfl
    · simp

/--
Standard IEEE-754 `totalOrder` monotone bit-flip key:
- Negative bit-patterns (`sign = 1`) have all 64 bits inverted (`b ^^^ ALL_ONES`),
  reversing magnitude order and placing them in `[0x0000000000000000, 0x7FFFFFFFFFFFFFFF]`.
- Non-negative bit-patterns (`sign = 0`) have only the sign bit flipped (`b ^^^ SIGN_MASK`),
  preserving magnitude order and placing them in `[0x8000000000000000, 0xFFFFFFFFFFFFFFFF]`.
-/
def totalOrderKey (bits : UInt64) : UInt64 :=
  if (bits &&& SIGN_MASK) != 0 then
    bits ^^^ ALL_ONES
  else
    bits ^^^ SIGN_MASK

/-- Explicit inverse of `totalOrderKey`. -/
def fromTotalOrderKey (key : UInt64) : UInt64 :=
  if (key &&& SIGN_MASK) != 0 then
    key ^^^ SIGN_MASK
  else
    key ^^^ ALL_ONES

private theorem uint64_xor_cancel (x m : UInt64) : (x ^^^ m) ^^^ m = x := by
  apply UInt64.eq_of_toBitVec_eq
  simp [UInt64.toBitVec_xor, BitVec.xor_assoc]

private theorem sign_mask_getLsbD_lt (i : Nat) (hlt : i < 63) :
    SIGN_MASK.toBitVec.getLsbD i = false := by
  have : SIGN_MASK.toBitVec = BitVec.ofNat 64 (2 ^ 63) := rfl
  rw [this, BitVec.getLsbD_ofNat]
  have hdiv : 2 ^ 63 / 2 ^ i = 2 ^ (63 - i) := by
    rw [Nat.pow_div (Nat.le_of_lt hlt) (by decide)]
  simp [Nat.testBit, Nat.shiftRight_eq_div_pow, hdiv]
  omega

private theorem sign_mask_and_all_ones (b : UInt64) :
    ((b ^^^ ALL_ONES) &&& SIGN_MASK) = (b &&& SIGN_MASK) ^^^ SIGN_MASK := by
  apply UInt64.eq_of_toBitVec_eq
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp only [UInt64.toBitVec_and, UInt64.toBitVec_xor, BitVec.getLsbD_and, BitVec.getLsbD_xor]
  by_cases h63 : i = 63
  · subst h63
    have ha : ALL_ONES.toBitVec.getLsbD 63 = true := rfl
    have hs : SIGN_MASK.toBitVec.getLsbD 63 = true := rfl
    rw [ha, hs]
    cases b.toBitVec.getLsbD 63 <;> rfl
  · have hs : SIGN_MASK.toBitVec.getLsbD i = false := sign_mask_getLsbD_lt i (by omega)
    rw [hs]
    simp

private theorem sign_mask_and_sign_mask (b : UInt64) :
    ((b ^^^ SIGN_MASK) &&& SIGN_MASK) = (b &&& SIGN_MASK) ^^^ SIGN_MASK := by
  apply UInt64.eq_of_toBitVec_eq
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp only [UInt64.toBitVec_and, UInt64.toBitVec_xor, BitVec.getLsbD_and, BitVec.getLsbD_xor]
  by_cases h63 : i = 63
  · subst h63
    have hs : SIGN_MASK.toBitVec.getLsbD 63 = true := rfl
    rw [hs]
    cases b.toBitVec.getLsbD 63 <;> rfl
  · have hs : SIGN_MASK.toBitVec.getLsbD i = false := sign_mask_getLsbD_lt i (by omega)
    rw [hs]
    simp

private theorem and_sign_mask_cases (b : UInt64) :
    (b &&& SIGN_MASK) = 0 ∨ (b &&& SIGN_MASK) = SIGN_MASK := by
  have hbit : ((b &&& SIGN_MASK).toBitVec.getLsbD 63 = false) ∨
              ((b &&& SIGN_MASK).toBitVec.getLsbD 63 = true) := by
    cases (b &&& SIGN_MASK).toBitVec.getLsbD 63 <;> simp
  rcases hbit with h0 | h1
  · left
    apply UInt64.eq_of_toBitVec_eq
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    by_cases h63 : i = 63
    · subst h63
      simpa using h0
    · simp only [UInt64.toBitVec_and, BitVec.getLsbD_and]
      have hsm : SIGN_MASK.toBitVec.getLsbD i = false := sign_mask_getLsbD_lt i (by omega)
      simp [hsm]
  · right
    apply UInt64.eq_of_toBitVec_eq
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    by_cases h63 : i = 63
    · subst h63
      rw [h1]
      rfl
    · simp only [UInt64.toBitVec_and, BitVec.getLsbD_and]
      have hsm : SIGN_MASK.toBitVec.getLsbD i = false := sign_mask_getLsbD_lt i (by omega)
      simp [hsm]

theorem fromTotalOrderKey_totalOrderKey (b : UInt64) :
    fromTotalOrderKey (totalOrderKey b) = b := by
  unfold totalOrderKey fromTotalOrderKey
  rcases and_sign_mask_cases b with h0 | h1
  · have hcond : ((b &&& SIGN_MASK) != 0) = false := by simp [h0]
    rw [hcond]
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hkey : ((b ^^^ SIGN_MASK) &&& SIGN_MASK) = SIGN_MASK := by
      rw [sign_mask_and_sign_mask, h0]
      rfl
    have hcond2 : (((b ^^^ SIGN_MASK) &&& SIGN_MASK) != 0) = true := by
      rw [hkey]
      rfl
    rw [hcond2]
    simp only [↓reduceIte]
    exact uint64_xor_cancel b SIGN_MASK
  · have hcond : ((b &&& SIGN_MASK) != 0) = true := by
      rw [h1]
      rfl
    rw [hcond]
    simp only [↓reduceIte]
    have hkey : ((b ^^^ ALL_ONES) &&& SIGN_MASK) = 0 := by
      rw [sign_mask_and_all_ones, h1]
      rfl
    have hcond2 : (((b ^^^ ALL_ONES) &&& SIGN_MASK) != 0) = false := by
      rw [hkey]
      rfl
    rw [hcond2]
    simp only [Bool.false_eq_true, ↓reduceIte]
    exact uint64_xor_cancel b ALL_ONES

/-- `totalOrderKey` is strictly injective on all 64-bit IEEE-754 bit patterns. -/
theorem totalOrderKey_injective {a b : UInt64}
    (h : totalOrderKey a = totalOrderKey b) : a = b := by
  have := congrArg fromTotalOrderKey h
  simpa [fromTotalOrderKey_totalOrderKey] using this

/-- Canonical IEEE-754 binary64 wrapper for Gift's `TotalF64`. -/
structure TotalF64 where
  bits : UInt64
  canonical : canonicalize bits = bits

namespace TotalF64

theorem ext {a b : TotalF64} (h : a.bits = b.bits) : a = b := by
  cases a
  cases b
  cases h
  rfl

/-- Smart constructor that canonicalizes arbitrary IEEE-754 binary64 bit patterns. -/
def ofBits (b : UInt64) : TotalF64 :=
  ⟨canonicalize b, canonicalize_idempotent b⟩

/-- Monotone unsigned total-order key for a canonical `TotalF64`. -/
def key (x : TotalF64) : UInt64 :=
  totalOrderKey x.bits

/-- Total order relation on `TotalF64`. -/
def le (a b : TotalF64) : Prop :=
  a.key ≤ b.key

/-- Three-way comparison on `TotalF64`. -/
def cmp (a b : TotalF64) : Ordering :=
  compare a.key b.key

/-- Deterministic bit-level hash of a canonical `TotalF64` (SplitMix64-style finalizer). -/
def hash (a : TotalF64) : UInt64 :=
  let x := a.bits
  let x := (x ^^^ (x >>> 30)) * 0xbf58476d1ce4e5b9
  let x := (x ^^^ (x >>> 27)) * 0x94d049bb133111eb
  x ^^^ (x >>> 31)

/-- `-0.0` and `+0.0` canonicalize to the exact same `TotalF64`. -/
theorem neg_zero_eq_pos_zero : ofBits NEG_ZERO = ofBits POS_ZERO := by
  apply ext
  rfl

/-- All IEEE-754 NaN bit-patterns collapse to the unique canonical quiet NaN. -/
theorem nan_unique (b₁ b₂ : UInt64) (h₁ : isNaN b₁ = true) (h₂ : isNaN b₂ = true) :
    ofBits b₁ = ofBits b₂ := by
  apply ext
  simp [ofBits, canonicalize, h₁, h₂]

end TotalF64

/-! ### Total Order & Eq-Ord-Hash Coherence Theorems -/

theorem totalF64_le_refl (a : TotalF64) : TotalF64.le a a :=
  Nat.le_refl a.key.toNat

theorem totalF64_le_antisymm (a b : TotalF64)
    (hab : TotalF64.le a b) (hba : TotalF64.le b a) : a = b := by
  have hnat : a.key.toNat = b.key.toNat := Nat.le_antisymm hab hba
  have hkey : a.key = b.key := UInt64.eq_of_toBitVec_eq (BitVec.eq_of_toNat_eq hnat)
  exact TotalF64.ext (totalOrderKey_injective hkey)

theorem totalF64_le_trans (a b c : TotalF64)
    (hab : TotalF64.le a b) (hbc : TotalF64.le b c) : TotalF64.le a c :=
  Nat.le_trans hab hbc

theorem totalF64_le_total (a b : TotalF64) :
    TotalF64.le a b ∨ TotalF64.le b a :=
  Nat.le_total a.key.toNat b.key.toNat

/--
100% Eq-Ord-Hash coherence on `TotalF64`:
1. `cmp a b = .eq ↔ a = b` (exact agreement between `Ord` and `Eq`, eliminating NaN map corruption),
2. `a = b → hash a = hash b` (exact agreement between `Eq` and `Hash`).
-/
theorem totalF64_eq_ord_hash_coherent (a b : TotalF64) :
    (TotalF64.cmp a b = .eq ↔ a = b) ∧ (a = b → TotalF64.hash a = TotalF64.hash b) := by
  constructor
  · constructor
    · intro hcmp
      unfold TotalF64.cmp at hcmp
      have hkey : a.key = b.key := by
        simp only [compare, compareOfLessAndEq] at hcmp
        split at hcmp
        · contradiction
        · split at hcmp
          · assumption
          · contradiction
      exact TotalF64.ext (totalOrderKey_injective hkey)
    · intro hab
      subst hab
      unfold TotalF64.cmp
      simp [compare, compareOfLessAndEq]
  · intro hab
    subst hab
    rfl


/-!
===============================================================================
Part 2: `Decimal<S>` Fixed-Scale Exact Arithmetic & Ledger Conservation
===============================================================================
-/

/-- Exact fixed-scale decimal number: represents `mantissa * 10^(-scale)`. -/
structure Decimal (scale : Nat) where
  mantissa : Int
  deriving DecidableEq, Repr

namespace Decimal

theorem ext {s : Nat} {a b : Decimal s} (h : a.mantissa = b.mantissa) : a = b := by
  cases a
  cases b
  cases h
  rfl

def zero {s : Nat} : Decimal s := ⟨0⟩

def add {s : Nat} (a b : Decimal s) : Decimal s :=
  ⟨a.mantissa + b.mantissa⟩

def sub {s : Nat} (a b : Decimal s) : Decimal s :=
  ⟨a.mantissa - b.mantissa⟩

def neg {s : Nat} (a : Decimal s) : Decimal s :=
  ⟨-a.mantissa⟩

/-- Double-entry transfer of `amt` from `fromBal` to `toBal`. -/
def transfer {s : Nat} (fromBal toBal amt : Decimal s) : Decimal s × Decimal s :=
  (sub fromBal amt, add toBal amt)

/-- Exact sum of a list of fixed-scale decimal balances or ledger entries. -/
def sum {s : Nat} : List (Decimal s) → Decimal s
  | [] => zero
  | x :: xs => add x (sum xs)

/-- Post a single delta to account `idx` in a ledger (no-op if out of bounds). -/
def postEntry {s : Nat} : List (Decimal s) → Nat → Decimal s → List (Decimal s)
  | [], _, _ => []
  | b :: bs, 0, delta => add b delta :: bs
  | b :: bs, n + 1, delta => b :: postEntry bs n delta

/-- Post a sequence of `(accountIndex, delta)` entries to a ledger. -/
def postEntries {s : Nat} (accounts : List (Decimal s)) : List (Nat × Decimal s) → List (Decimal s)
  | [] => accounts
  | e :: es => postEntries (postEntry accounts e.1 e.2) es

theorem add_zero {s : Nat} (a : Decimal s) : add a zero = a := by
  apply ext
  exact Int.add_zero a.mantissa

theorem zero_add {s : Nat} (a : Decimal s) : add zero a = a := by
  apply ext
  exact Int.zero_add a.mantissa

theorem add_neg_cancel {s : Nat} (a : Decimal s) : add a (neg a) = zero := by
  apply ext
  exact Int.add_right_neg a.mantissa

theorem sub_eq_add_neg {s : Nat} (a b : Decimal s) : sub a b = add a (neg b) := by
  apply ext
  exact Int.sub_eq_add_neg

theorem postEntry_length {s : Nat} (accounts : List (Decimal s)) (idx : Nat) (delta : Decimal s) :
    (postEntry accounts idx delta).length = accounts.length := by
  induction accounts generalizing idx with
  | nil => rfl
  | cons b bs ih =>
    cases idx with
    | zero => rfl
    | succ n =>
      simp only [postEntry, List.length_cons]
      exact congrArg Nat.succ (ih n)

theorem postEntry_sum {s : Nat} (accounts : List (Decimal s)) (idx : Nat) (delta : Decimal s)
    (hidx : idx < accounts.length) :
    sum (postEntry accounts idx delta) = add (sum accounts) delta := by
  induction accounts generalizing idx with
  | nil =>
    cases hidx
  | cons b bs ih =>
    cases idx with
    | zero =>
      simp only [postEntry, sum]
      apply ext
      simp only [add]
      omega
    | succ n =>
      simp only [postEntry, sum]
      have hn : n < bs.length := Nat.lt_of_succ_lt_succ hidx
      rw [ih n hn]
      apply ext
      simp only [add]
      omega

end Decimal

/-! ### Exact Decimal Arithmetic & Double-Entry Conservation Theorems -/

theorem decimal_add_comm {s : Nat} (a b : Decimal s) :
    Decimal.add a b = Decimal.add b a := by
  apply Decimal.ext
  exact Int.add_comm a.mantissa b.mantissa

theorem decimal_add_assoc {s : Nat} (a b c : Decimal s) :
    Decimal.add (Decimal.add a b) c = Decimal.add a (Decimal.add b c) := by
  apply Decimal.ext
  exact Int.add_assoc a.mantissa b.mantissa c.mantissa

/--
Double-entry transfer conservation:
transferring `amt` from `balA` to `balB` strictly preserves `balA + balB`.
-/
theorem decimal_transfer_conservation {s : Nat} (balA balB amt : Decimal s) :
    let (balA', balB') := Decimal.transfer balA balB amt
    Decimal.add balA' balB' = Decimal.add balA balB := by
  simp only [Decimal.transfer]
  apply Decimal.ext
  simp only [Decimal.add, Decimal.sub]
  omega

private theorem postEntries_sum_aux {s : Nat}
    (entries : List (Nat × Decimal s)) (accounts : List (Decimal s))
    (hvalid : ∀ e ∈ entries, e.1 < accounts.length) :
    Decimal.sum (Decimal.postEntries accounts entries) =
      Decimal.add (Decimal.sum accounts) (Decimal.sum (entries.map Prod.snd)) := by
  induction entries generalizing accounts with
  | nil =>
    simp only [Decimal.postEntries, List.map_nil, Decimal.sum]
    exact (Decimal.add_zero (Decimal.sum accounts)).symm
  | cons e es ih =>
    simp only [Decimal.postEntries, List.map_cons, Decimal.sum]
    have he : e.1 < accounts.length := hvalid e (List.Mem.head es)
    have hvalid' : ∀ e' ∈ es, e'.1 < (Decimal.postEntry accounts e.1 e.2).length := by
      intro e' he'
      rw [Decimal.postEntry_length]
      exact hvalid e' (List.Mem.tail e he')
    rw [ih (Decimal.postEntry accounts e.1 e.2) hvalid']
    rw [Decimal.postEntry_sum accounts e.1 e.2 he]
    exact decimal_add_assoc (Decimal.sum accounts) e.2 (Decimal.sum (es.map Prod.snd))

/--
Multi-entry balanced ledger conservation invariant:
posting any sequence of valid `(accountIdx, delta)` journal entries whose deltas sum to `0`
strictly preserves the total sum of all account balances in the ledger.
-/
theorem decimal_multi_entry_ledger_conservation {s : Nat}
    (accounts : List (Decimal s)) (entries : List (Nat × Decimal s))
    (hvalid : ∀ e ∈ entries, e.1 < accounts.length)
    (hbalanced : Decimal.sum (entries.map Prod.snd) = Decimal.zero) :
    Decimal.sum (Decimal.postEntries accounts entries) = Decimal.sum accounts := by
  rw [postEntries_sum_aux entries accounts hvalid, hbalanced, Decimal.add_zero]


/-!
===============================================================================
Part 3: `Z^7` SI Dimensional Vector Algebra
===============================================================================
-/

/-- 7-dimensional integer exponent vector for the 7 SI base units:
    metre (`m`), kilogram (`kg`), second (`s`), ampere (`a`),
    kelvin (`k`), mole (`mol`), candela (`cd`). -/
structure DimVec where
  m   : Int
  kg  : Int
  s   : Int
  a   : Int
  k   : Int
  mol : Int
  cd  : Int
  deriving DecidableEq, Repr

/-- Dimensionless identity vector `(0, 0, 0, 0, 0, 0, 0)`. -/
def dimOne : DimVec :=
  ⟨0, 0, 0, 0, 0, 0, 0⟩

/-- Componentwise dimension multiplication (addition of exponents). -/
def dimMul (d₁ d₂ : DimVec) : DimVec :=
  ⟨ d₁.m   + d₂.m
  , d₁.kg  + d₂.kg
  , d₁.s   + d₂.s
  , d₁.a   + d₂.a
  , d₁.k   + d₂.k
  , d₁.mol + d₂.mol
  , d₁.cd  + d₂.cd ⟩

/-- Componentwise dimension division (subtraction of exponents). -/
def dimDiv (d₁ d₂ : DimVec) : DimVec :=
  ⟨ d₁.m   - d₂.m
  , d₁.kg  - d₂.kg
  , d₁.s   - d₂.s
  , d₁.a   - d₂.a
  , d₁.k   - d₂.k
  , d₁.mol - d₂.mol
  , d₁.cd  - d₂.cd ⟩

/-- Componentwise dimension inverse (negation of exponents). -/
def dimInv (d : DimVec) : DimVec :=
  ⟨-d.m, -d.kg, -d.s, -d.a, -d.k, -d.mol, -d.cd⟩

theorem dim_mul_assoc (d₁ d₂ d₃ : DimVec) :
    dimMul (dimMul d₁ d₂) d₃ = dimMul d₁ (dimMul d₂ d₃) := by
  cases d₁; cases d₂; cases d₃
  simp only [dimMul, Int.add_assoc]

theorem dim_mul_comm (d₁ d₂ : DimVec) :
    dimMul d₁ d₂ = dimMul d₂ d₁ := by
  cases d₁; cases d₂
  simp only [dimMul, Int.add_comm]

theorem dim_mul_one (d : DimVec) :
    dimMul d dimOne = d := by
  cases d
  simp only [dimMul, dimOne, Int.add_zero]

theorem dim_one_mul (d : DimVec) :
    dimMul dimOne d = d := by
  cases d
  simp only [dimMul, dimOne, Int.zero_add]

theorem dim_mul_inv (d : DimVec) :
    dimMul d (dimInv d) = dimOne := by
  cases d
  simp only [dimMul, dimInv, dimOne, Int.add_right_neg]

theorem dim_inv_mul (d : DimVec) :
    dimMul (dimInv d) d = dimOne := by
  cases d
  simp only [dimMul, dimInv, dimOne, Int.add_left_neg]

theorem dim_div_mul_cancel (d₁ d₂ : DimVec) :
    dimDiv (dimMul d₁ d₂) d₂ = d₁ := by
  cases d₁; cases d₂
  simp only [dimDiv, dimMul]
  congr 1 <;> omega

theorem dim_div_eq_mul_inv (d₁ d₂ : DimVec) :
    dimDiv d₁ d₂ = dimMul d₁ (dimInv d₂) := by
  cases d₁; cases d₂
  simp only [dimDiv, dimMul, dimInv, Int.sub_eq_add_neg]

/--
`DimVec` under `(dimMul, dimOne, dimInv, dimDiv)` forms an Abelian group with
exact unit cancellation:
1. Associativity of `dimMul`
2. Commutativity of `dimMul`
3. Right & left identity `dimOne`
4. Right & left inverse `dimInv`
5. Exact unit cancellation `dimDiv (dimMul d₁ d₂) d₂ = d₁`
-/
theorem dim_abelian_group :
    (∀ d₁ d₂ d₃ : DimVec, dimMul (dimMul d₁ d₂) d₃ = dimMul d₁ (dimMul d₂ d₃)) ∧
    (∀ d₁ d₂ : DimVec, dimMul d₁ d₂ = dimMul d₂ d₁) ∧
    (∀ d : DimVec, dimMul d dimOne = d) ∧
    (∀ d : DimVec, dimMul dimOne d = d) ∧
    (∀ d : DimVec, dimMul d (dimInv d) = dimOne) ∧
    (∀ d : DimVec, dimMul (dimInv d) d = dimOne) ∧
    (∀ d₁ d₂ : DimVec, dimDiv (dimMul d₁ d₂) d₂ = d₁) :=
  ⟨ dim_mul_assoc
  , dim_mul_comm
  , dim_mul_one
  , dim_one_mul
  , dim_mul_inv
  , dim_inv_mul
  , dim_div_mul_cancel ⟩

end Gift08

/-!
===============================================================================
Axiom Audit (`#print axioms`)
===============================================================================
-/

#print axioms Gift08.canonicalize_idempotent
#print axioms Gift08.fromTotalOrderKey_totalOrderKey
#print axioms Gift08.totalOrderKey_injective
#print axioms Gift08.TotalF64.neg_zero_eq_pos_zero
#print axioms Gift08.TotalF64.nan_unique
#print axioms Gift08.totalF64_le_refl
#print axioms Gift08.totalF64_le_antisymm
#print axioms Gift08.totalF64_le_trans
#print axioms Gift08.totalF64_le_total
#print axioms Gift08.totalF64_eq_ord_hash_coherent
#print axioms Gift08.decimal_add_comm
#print axioms Gift08.decimal_add_assoc
#print axioms Gift08.decimal_transfer_conservation
#print axioms Gift08.decimal_multi_entry_ledger_conservation
#print axioms Gift08.dim_mul_assoc
#print axioms Gift08.dim_mul_comm
#print axioms Gift08.dim_mul_one
#print axioms Gift08.dim_one_mul
#print axioms Gift08.dim_mul_inv
#print axioms Gift08.dim_inv_mul
#print axioms Gift08.dim_div_mul_cancel
#print axioms Gift08.dim_abelian_group
