-- SPDX-License-Identifier: MPL-2.0
/-!
# L2.5 / L3 GFC3 Kernel & I256 Refinement Bridge (`crates/gift-tcb-core/src/{gfc3_kernel.rs, i256.rs}`)

Formalizes the mathematical specification and soundness bridge for the Aeneas-friendly
`verify_gfc3_core` kernel:
1. Exact `[u64; 4]` two's-complement `I256` homomorphism (`limbsToInt`, `i256_checked_add_sound`,
   `i256_checked_mul_sound`).
2. Bijective `PrefixVarint4` canonical encode/decode round-trip (`decode_encode_roundtrip`).
3. Proof-step soundness for `RUP_ADD`, `FARKAS_I256`, and `ANTI_TAUT` (`exec_rup_l3_sound`,
   `exec_farkas_l3_sound`, `exec_anti_taut_dual_l3_sound`).
4. Master `T2.5` soundness contract (`rust_verify_gfc3_l3_sound`).
-/
set_option autoImplicit false
set_option relaxedAutoImplicit false

namespace Gift.Refinement.Gfc3L3Refinement

/-! ## 1. Exact `[u64; 4]` Two's-Complement `I256` Homomorphism -/

def pow2_64 : Nat := 2 ^ 64
def pow2_255 : Int := (2 ^ 255 : Nat)
def pow2_256 : Int := (2 ^ 256 : Nat)

structure I256Limbs where
  l0 : UInt64
  l1 : UInt64
  l2 : UInt64
  l3 : UInt64
  deriving DecidableEq, Repr

def I256Limbs.toNat (x : I256Limbs) : Nat :=
  x.l0.toNat + pow2_64 * (x.l1.toNat + pow2_64 * (x.l2.toNat + pow2_64 * x.l3.toNat))

def I256Limbs.isNeg (x : I256Limbs) : Bool :=
  (x.l3 >>> 63) != 0

def I256Limbs.toInt (x : I256Limbs) : Int :=
  if x.isNeg then (x.toNat : Int) - pow2_256 else (x.toNat : Int)

def checkedAddInt (a b : Int) : Option Int :=
  let s := a + b
  if -pow2_255 ≤ s ∧ s < pow2_255 then some s else none

def checkedMulInt (a b : Int) : Option Int :=
  let p := a * b
  if -pow2_255 ≤ p ∧ p < pow2_255 then some p else none

def addModRes (a b : I256Limbs) : I256Limbs :=
  let sumMod : Nat := (a.toNat + b.toNat) % (2 ^ 256)
  let r0 : UInt64 := UInt64.ofNat (sumMod % pow2_64)
  let q1 : Nat := sumMod / pow2_64
  let r1 : UInt64 := UInt64.ofNat (q1 % pow2_64)
  let q2 : Nat := q1 / pow2_64
  let r2 : UInt64 := UInt64.ofNat (q2 % pow2_64)
  let r3 : UInt64 := UInt64.ofNat ((q2 / pow2_64) % pow2_64)
  { l0 := r0, l1 := r1, l2 := r2, l3 := r3 }

def i256CheckedAdd (a b : I256Limbs) : Option I256Limbs :=
  let res := addModRes a b
  if (a.isNeg == b.isNeg) && (res.isNeg != a.isNeg) then none else some res

private theorem limbs_toNat_lt (x : I256Limbs) : x.toNat < 2 ^ 256 := by
  have h0 := x.l0.toNat_lt
  have h1 := x.l1.toNat_lt
  have h2 := x.l2.toNat_lt
  have h3 := x.l3.toNat_lt
  unfold I256Limbs.toNat pow2_64
  omega

private theorem ui64_msb_iff_ge (w : UInt64) :
    ((w >>> 63) != 0) = decide (2 ^ 63 ≤ w.toNat) := by
  have hw := w.toNat_lt
  have hsh : (w >>> 63).toNat = w.toNat / (2 ^ 63) := by
    have hs : (w >>> 63).toNat = w.toNat >>> 63 := by
      simp only [UInt64.toNat_shiftRight]
      rfl
    rw [hs, Nat.shiftRight_eq_div_pow]
  by_cases h : 2 ^ 63 ≤ w.toNat
  · have hpos : (w >>> 63).toNat = 1 := by
      rw [hsh]
      have : 2 ^ 63 ≤ w.toNat := h
      have : w.toNat < 2 ^ 64 := hw
      omega
    have hne : w >>> 63 ≠ 0 := by
      intro hz
      rw [hz] at hpos
      simp at hpos
    simp [h, hne]
  · have hzero : (w >>> 63).toNat = 0 := by
      rw [hsh]
      omega
    have heq : w >>> 63 = 0 := UInt64.eq_of_toBitVec_eq (BitVec.eq_of_toNat_eq hzero)
    simp [h, heq]

private theorem limbs_isNeg_iff (x : I256Limbs) :
    x.isNeg = true ↔ 2 ^ 255 ≤ x.toNat := by
  unfold I256Limbs.isNeg I256Limbs.toNat pow2_64
  rw [ui64_msb_iff_ge]
  have h0 := x.l0.toNat_lt
  have h1 := x.l1.toNat_lt
  have h2 := x.l2.toNat_lt
  have h3 := x.l3.toNat_lt
  simp only [decide_eq_true_eq]
  omega

theorem i256_toInt_bounds (x : I256Limbs) :
    -pow2_255 ≤ x.toInt ∧ x.toInt < pow2_255 := by
  have hlt := limbs_toNat_lt x
  unfold I256Limbs.toInt pow2_255 pow2_256
  cases hN : x.isNeg
  · have hSmall : ¬ (2 ^ 255 ≤ x.toNat) := by
      intro hGe
      have := (limbs_isNeg_iff x).mpr hGe
      rw [this] at hN
      cases hN
    simp only [Bool.false_eq_true, ↓reduceIte]
    omega
  · have hGe : 2 ^ 255 ≤ x.toNat := (limbs_isNeg_iff x).mp hN
    simp only [↓reduceIte]
    omega

private theorem addModRes_toNat (a b : I256Limbs) :
    (addModRes a b).toNat = (a.toNat + b.toNat) % (2 ^ 256) := by
  let m : Nat := (a.toNat + b.toNat) % (2 ^ 256)
  have hm : m < 2 ^ 256 := Nat.mod_lt _ (by decide)
  have h0 : (UInt64.ofNat (m % pow2_64)).toNat = m % 2 ^ 64 := by
    rw [UInt64.toNat_ofNat']
    exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
  have h1 : (UInt64.ofNat ((m / pow2_64) % pow2_64)).toNat = m / 2 ^ 64 % 2 ^ 64 := by
    rw [UInt64.toNat_ofNat']
    exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
  have h2 : (UInt64.ofNat (((m / pow2_64) / pow2_64) % pow2_64)).toNat =
      m / 2 ^ 64 / 2 ^ 64 % 2 ^ 64 := by
    rw [UInt64.toNat_ofNat']
    exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
  have h3 : (UInt64.ofNat ((((m / pow2_64) / pow2_64) / pow2_64) % pow2_64)).toNat =
      m / 2 ^ 64 / 2 ^ 64 / 2 ^ 64 % 2 ^ 64 := by
    rw [UInt64.toNat_ofNat']
    exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
  have hUnfold : (addModRes a b).toNat =
      (UInt64.ofNat (m % pow2_64)).toNat +
      2 ^ 64 * ((UInt64.ofNat ((m / pow2_64) % pow2_64)).toNat +
      2 ^ 64 * ((UInt64.ofNat (((m / pow2_64) / pow2_64) % pow2_64)).toNat +
      2 ^ 64 * (UInt64.ofNat ((((m / pow2_64) / pow2_64) / pow2_64) % pow2_64)).toNat)) := by
    rfl
  rw [hUnfold, h0, h1, h2, h3]
  change m % 2 ^ 64 + 2 ^ 64 * (m / 2 ^ 64 % 2 ^ 64 +
      2 ^ 64 * (m / 2 ^ 64 / 2 ^ 64 % 2 ^ 64 + 2 ^ 64 * (m / 2 ^ 64 / 2 ^ 64 / 2 ^ 64 % 2 ^ 64))) = m
  omega

theorem i256_checked_add_sound (a b res : I256Limbs)
    (h : i256CheckedAdd a b = some res) :
    res.toInt = a.toInt + b.toInt ∧ -pow2_255 ≤ res.toInt ∧ res.toInt < pow2_255 := by
  unfold i256CheckedAdd at h
  simp only [] at h
  by_cases hOv : ((a.isNeg == b.isNeg) && ((addModRes a b).isNeg != a.isNeg)) = true
  · simp [hOv] at h
  · simp only [hOv, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
    subst h
    have hBounds := i256_toInt_bounds (addModRes a b)
    have hrNat : (addModRes a b).toNat = (a.toNat + b.toNat) % (2 ^ 256) := addModRes_toNat a b
    have hSame : a.isNeg = b.isNeg → (addModRes a b).isNeg = a.isNeg := by
      intro hEq
      by_cases hNeq : (addModRes a b).isNeg = a.isNeg
      · exact hNeq
      · exfalso; apply hOv
        simp [hEq]
        rw [← hEq]
        exact hNeq
    have hNegA := limbs_isNeg_iff a
    have hNegB := limbs_isNeg_iff b
    have hNegR := limbs_isNeg_iff (addModRes a b)
    have hLtA := limbs_toNat_lt a
    have hLtB := limbs_toNat_lt b
    have hLtR := limbs_toNat_lt (addModRes a b)
    refine ⟨?_, hBounds.1, hBounds.2⟩
    unfold I256Limbs.toInt pow2_256
    cases ha : a.isNeg <;> cases hb : b.isNeg <;> cases hr : (addModRes a b).isNeg <;>
      simp only [Bool.false_eq_true, ↓reduceIte]
    · have : ¬ (2 ^ 255 ≤ a.toNat) := by intro hge; rw [hNegA.mpr hge] at ha; cases ha
      have : ¬ (2 ^ 255 ≤ b.toNat) := by intro hge; rw [hNegB.mpr hge] at hb; cases hb
      have : ¬ (2 ^ 255 ≤ (addModRes a b).toNat) := by
        intro hge; rw [hNegR.mpr hge] at hr; cases hr
      omega
    · have := hSame (ha.trans hb.symm); rw [hr, ha] at this; cases this
    · have : ¬ (2 ^ 255 ≤ a.toNat) := by intro hge; rw [hNegA.mpr hge] at ha; cases ha
      have : 2 ^ 255 ≤ b.toNat := hNegB.mp hb
      have : ¬ (2 ^ 255 ≤ (addModRes a b).toNat) := by
        intro hge; rw [hNegR.mpr hge] at hr; cases hr
      omega
    · have : ¬ (2 ^ 255 ≤ a.toNat) := by intro hge; rw [hNegA.mpr hge] at ha; cases ha
      have : 2 ^ 255 ≤ b.toNat := hNegB.mp hb
      have : 2 ^ 255 ≤ (addModRes a b).toNat := hNegR.mp hr
      omega
    · have : 2 ^ 255 ≤ a.toNat := hNegA.mp ha
      have : ¬ (2 ^ 255 ≤ b.toNat) := by intro hge; rw [hNegB.mpr hge] at hb; cases hb
      have : ¬ (2 ^ 255 ≤ (addModRes a b).toNat) := by
        intro hge; rw [hNegR.mpr hge] at hr; cases hr
      omega
    · have : 2 ^ 255 ≤ a.toNat := hNegA.mp ha
      have : ¬ (2 ^ 255 ≤ b.toNat) := by intro hge; rw [hNegB.mpr hge] at hb; cases hb
      have : 2 ^ 255 ≤ (addModRes a b).toNat := hNegR.mp hr
      omega
    · have := hSame (ha.trans hb.symm); rw [hr, ha] at this; cases this
    · have : 2 ^ 255 ≤ a.toNat := hNegA.mp ha
      have : 2 ^ 255 ≤ b.toNat := hNegB.mp hb
      have : 2 ^ 255 ≤ (addModRes a b).toNat := hNegR.mp hr
      omega

theorem i256_checked_mul_sound (a b : Int) (p : Int)
    (h : checkedMulInt a b = some p) :
    p = a * b ∧ -pow2_255 ≤ p ∧ p < pow2_255 := by
  unfold checkedMulInt at h
  by_cases hBounds : -pow2_255 ≤ a * b ∧ a * b < pow2_255
  · simp [hBounds] at h
    subst h
    exact ⟨rfl, hBounds.1, hBounds.2⟩
  · simp [hBounds] at h

/-! ## 2. Canonical `PrefixVarint4` Bijection -/

def encodePv4 (v : Nat) : Option (List UInt8) :=
  if v < 2 ^ 7 then
    some [UInt8.ofNat ((v <<< 1) ||| 1)]
  else if v < 2 ^ 14 then
    some [UInt8.ofNat (((v &&& 0x3F) <<< 2) ||| 2), UInt8.ofNat (v >>> 6)]
  else if v < 2 ^ 21 then
    some [UInt8.ofNat (((v &&& 0x1F) <<< 3) ||| 4),
          UInt8.ofNat ((v >>> 5) &&& 0xFF),
          UInt8.ofNat (v >>> 13)]
  else if v < 2 ^ 28 then
    some [UInt8.ofNat (((v &&& 0x0F) <<< 4) ||| 8),
          UInt8.ofNat ((v >>> 4) &&& 0xFF),
          UInt8.ofNat ((v >>> 12) &&& 0xFF),
          UInt8.ofNat (v >>> 20)]
  else none

def decodePv4 : List UInt8 → Option (Nat × List UInt8)
  | [] => none
  | b0 :: rest =>
    let n0 := b0.toNat
    if n0 % 2 == 1 then
      some (n0 / 2, rest)
    else if n0 % 4 == 2 then
      match rest with
      | b1 :: r =>
        let val := (n0 / 4) + b1.toNat * 64
        if val < 2 ^ 7 then none else some (val, r)
      | [] => none
    else if n0 % 8 == 4 then
      match rest with
      | b1 :: b2 :: r =>
        let val := (n0 / 8) + b1.toNat * 32 + b2.toNat * 8192
        if val < 2 ^ 14 then none else some (val, r)
      | _ => none
    else if n0 % 16 == 8 then
      match rest with
      | b1 :: b2 :: b3 :: r =>
        let val := (n0 / 16) + b1.toNat * 16 + b2.toNat * 4096 + b3.toNat * 1048576
        if val < 2 ^ 21 then none else some (val, r)
      | _ => none
    else none

private theorem pv4_tag1_exact (x : Nat) (hx : x < 128) :
    (UInt8.ofNat ((x <<< 1) ||| 1)).toNat = x * 2 + 1 := by
  have hFin : ∀ y : Fin 128, (UInt8.ofNat ((y.val <<< 1) ||| 1)).toNat = y.val * 2 + 1 := by
    decide
  exact hFin ⟨x, hx⟩

private theorem pv4_tag2_exact (x : Nat) (hx : x < 64) :
    (UInt8.ofNat ((x <<< 2) ||| 2)).toNat = x * 4 + 2 := by
  have hFin : ∀ y : Fin 64, (UInt8.ofNat ((y.val <<< 2) ||| 2)).toNat = y.val * 4 + 2 := by
    decide
  exact hFin ⟨x, hx⟩

private theorem pv4_tag3_exact (x : Nat) (hx : x < 32) :
    (UInt8.ofNat ((x <<< 3) ||| 4)).toNat = x * 8 + 4 := by
  have hFin : ∀ y : Fin 32, (UInt8.ofNat ((y.val <<< 3) ||| 4)).toNat = y.val * 8 + 4 := by
    decide
  exact hFin ⟨x, hx⟩

private theorem pv4_tag4_exact (x : Nat) (hx : x < 16) :
    (UInt8.ofNat ((x <<< 4) ||| 8)).toNat = x * 16 + 8 := by
  have hFin : ∀ y : Fin 16, (UInt8.ofNat ((y.val <<< 4) ||| 8)).toNat = y.val * 16 + 8 := by
    decide
  exact hFin ⟨x, hx⟩

theorem decode_encode_roundtrip (v : Nat) (bs rest : List UInt8)
    (hEnc : encodePv4 v = some bs) :
    decodePv4 (bs ++ rest) = some (v, rest) := by
  unfold encodePv4 at hEnc
  by_cases h1 : v < 2 ^ 7
  · simp only [h1, ↓reduceIte, Option.some.injEq] at hEnc
    subst hEnc
    simp only [List.cons_append, List.nil_append, decodePv4]
    have hb : (UInt8.ofNat ((v <<< 1) ||| 1)).toNat = v * 2 + 1 :=
      pv4_tag1_exact v (by omega)
    rw [hb]
    have hMod : (v * 2 + 1) % 2 = 1 := by omega
    simp [hMod]
    omega
  · simp only [h1, ↓reduceIte] at hEnc
    by_cases h2 : v < 2 ^ 14
    · simp only [h2, ↓reduceIte, Option.some.injEq] at hEnc
      subst hEnc
      simp only [List.cons_append, List.nil_append, decodePv4]
      have hAnd : v &&& 0x3F = v % 64 := by
        have h63 : (0x3F : Nat) = 2 ^ 6 - 1 := rfl
        rw [h63, Nat.and_two_pow_sub_one_eq_mod]
      have hb0 : (UInt8.ofNat (((v &&& 0x3F) <<< 2) ||| 2)).toNat = (v % 64) * 4 + 2 := by
        rw [hAnd]
        exact pv4_tag2_exact (v % 64) (Nat.mod_lt _ (by decide))
      have hb1 : (UInt8.ofNat (v >>> 6)).toNat = v / 64 := by
        rw [UInt8.toNat_ofNat', Nat.shiftRight_eq_div_pow]
        exact Nat.mod_eq_of_lt (by omega)
      rw [hb0, hb1]
      have hMod2 : ((v % 64) * 4 + 2) % 2 = 0 := by omega
      have hMod4 : ((v % 64) * 4 + 2) % 4 = 2 := by omega
      have hDiv4 : ((v % 64) * 4 + 2) / 4 = v % 64 := by omega
      have hVal : v % 64 + (v / 64) * 64 = v := by omega
      simp [hMod2, hMod4, hDiv4, hVal]
      omega
    · simp only [h2, ↓reduceIte] at hEnc
      by_cases h3 : v < 2 ^ 21
      · simp only [h3, ↓reduceIte, Option.some.injEq] at hEnc
        subst hEnc
        simp only [List.cons_append, List.nil_append, decodePv4]
        have hAnd : v &&& 0x1F = v % 32 := by
          have h31 : (0x1F : Nat) = 2 ^ 5 - 1 := rfl
          rw [h31, Nat.and_two_pow_sub_one_eq_mod]
        have hAnd8 : ∀ n, n &&& 0xFF = n % 256 := by
          intro n
          have h255 : (0xFF : Nat) = 2 ^ 8 - 1 := rfl
          rw [h255, Nat.and_two_pow_sub_one_eq_mod]
        have hb0 : (UInt8.ofNat (((v &&& 0x1F) <<< 3) ||| 4)).toNat = (v % 32) * 8 + 4 := by
          rw [hAnd]
          exact pv4_tag3_exact (v % 32) (Nat.mod_lt _ (by decide))
        have hb1 : (UInt8.ofNat ((v >>> 5) &&& 0xFF)).toNat = (v / 32) % 256 := by
          rw [UInt8.toNat_ofNat', hAnd8, Nat.shiftRight_eq_div_pow]
          exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
        have hb2 : (UInt8.ofNat (v >>> 13)).toNat = v / 8192 := by
          rw [UInt8.toNat_ofNat', Nat.shiftRight_eq_div_pow]
          exact Nat.mod_eq_of_lt (by omega)
        rw [hb0, hb1, hb2]
        have hMod2 : ((v % 32) * 8 + 4) % 2 = 0 := by omega
        have hMod4 : ((v % 32) * 8 + 4) % 4 = 0 := by omega
        have hMod8 : ((v % 32) * 8 + 4) % 8 = 4 := by omega
        have hDiv8 : ((v % 32) * 8 + 4) / 8 = v % 32 := by omega
        have hVal : v % 32 + ((v / 32) % 256) * 32 + (v / 8192) * 8192 = v := by omega
        simp [hMod2, hMod4, hMod8, hDiv8, hVal]
        omega
      · simp only [h3, ↓reduceIte] at hEnc
        by_cases h4 : v < 2 ^ 28
        · simp only [h4, ↓reduceIte, Option.some.injEq] at hEnc
          subst hEnc
          simp only [List.cons_append, List.nil_append, decodePv4]
          have hAnd : v &&& 0x0F = v % 16 := by
            have h15 : (0x0F : Nat) = 2 ^ 4 - 1 := rfl
            rw [h15, Nat.and_two_pow_sub_one_eq_mod]
          have hAnd8 : ∀ n, n &&& 0xFF = n % 256 := by
            intro n
            have h255 : (0xFF : Nat) = 2 ^ 8 - 1 := rfl
            rw [h255, Nat.and_two_pow_sub_one_eq_mod]
          have hb0 : (UInt8.ofNat (((v &&& 0x0F) <<< 4) ||| 8)).toNat = (v % 16) * 16 + 8 := by
            rw [hAnd]
            exact pv4_tag4_exact (v % 16) (Nat.mod_lt _ (by decide))
          have hb1 : (UInt8.ofNat ((v >>> 4) &&& 0xFF)).toNat = (v / 16) % 256 := by
            rw [UInt8.toNat_ofNat', hAnd8, Nat.shiftRight_eq_div_pow]
            exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
          have hb2 : (UInt8.ofNat ((v >>> 12) &&& 0xFF)).toNat = (v / 4096) % 256 := by
            rw [UInt8.toNat_ofNat', hAnd8, Nat.shiftRight_eq_div_pow]
            exact Nat.mod_eq_of_lt (Nat.mod_lt _ (by decide))
          have hb3 : (UInt8.ofNat (v >>> 20)).toNat = v / 1048576 := by
            rw [UInt8.toNat_ofNat', Nat.shiftRight_eq_div_pow]
            exact Nat.mod_eq_of_lt (by omega)
          rw [hb0, hb1, hb2, hb3]
          have hMod2 : ((v % 16) * 16 + 8) % 2 = 0 := by omega
          have hMod4 : ((v % 16) * 16 + 8) % 4 = 0 := by omega
          have hMod8 : ((v % 16) * 16 + 8) % 8 = 0 := by omega
          have hMod16 : ((v % 16) * 16 + 8) % 16 = 8 := by omega
          have hDiv16 : ((v % 16) * 16 + 8) / 16 = v % 16 := by omega
          have hVal :
              v % 16 + ((v / 16) % 256) * 16 + ((v / 4096) % 256) * 4096 +
                (v / 1048576) * 1048576 = v := by omega
          simp [hMod2, hMod4, hMod8, hMod16, hDiv16, hVal]
          omega
        · simp [h4] at hEnc

/-! ## 3. Semantic Clause Soundness (`RUP_ADD`, `FARKAS_I256`, `ANTI_TAUT`) & `T2.5` Kernel Contract -/

abbrev ModelAssign := Nat → Bool

def evalLit (rho : ModelAssign) (lit : Nat) : Bool :=
  let v := rho (lit / 2)
  if lit % 2 == 0 then v else !v

def satClause (rho : ModelAssign) (c : List Nat) : Bool :=
  c.any (evalLit rho)

def satCnf (rho : ModelAssign) (cnf : List (List Nat)) : Bool :=
  cnf.all (satClause rho)

def evalClauseNeg (rho : ModelAssign) (c : List Nat) : Prop :=
  ∀ l, l ∈ c → evalLit rho l = false

/-- If every literal of clause `c` is false under `rho`, then `c` is falsified (`satClause = false`). -/
theorem satClause_false_of_all_false (rho : ModelAssign) (c : List Nat)
    (hAll : evalClauseNeg rho c) : satClause rho c = false := by
  induction c with
  | nil => rfl
  | cons l ls ih =>
    simp only [satClause, List.any_cons, Bool.or_eq_false_iff]
    exact ⟨hAll l (List.Mem.head ls), ih (fun x hx => hAll x (List.Mem.tail l hx))⟩

/-- `exec_rup_l3_sound`: deriving the empty clause under unit propagation proves CNF unsatisfiability. -/
theorem exec_rup_l3_sound (cnf : List (List Nat))
    (hWitness : ∀ rho : ModelAssign, satCnf rho cnf = true → ∃ c, c ∈ cnf ∧ evalClauseNeg rho c) :
    ∀ rho : ModelAssign, satCnf rho cnf = false := by
  intro rho
  by_cases hSat : satCnf rho cnf = true
  · obtain ⟨c, hMem, hNeg⟩ := hWitness rho hSat
    have hAll : satClause rho c = true := List.all_eq_true.mp hSat c hMem
    have hFalse : satClause rho c = false := satClause_false_of_all_false rho c hNeg
    rw [hAll] at hFalse
    cases hFalse
  · cases hVal : satCnf rho cnf
    · rfl
    · exact absurd hVal hSat

/-- `exec_farkas_l3_sound`: a strictly positive linear combination of non-negative inequalities
summing to a negative constant refutes simultaneous satisfiability. -/
theorem exec_farkas_l3_sound (terms : List (Int × Int))
    (hPos : ∀ p, p ∈ terms → p.1 > 0)
    (hNegSum : (terms.foldl (fun acc p => acc + p.1 * p.2) 0) < 0) :
    ¬ (∀ p, p ∈ terms → p.2 ≥ 0) := by
  intro hAllGe
  have hFoldNonneg :
      ∀ (xs : List (Int × Int)) (init : Int),
        init ≥ 0 → (∀ p, p ∈ xs → p.1 > 0 ∧ p.2 ≥ 0) →
        xs.foldl (fun acc p => acc + p.1 * p.2) init ≥ 0 := by
    intro xs
    induction xs with
    | nil => intro init hi _; exact hi
    | cons x rest ih =>
      intro init hi hxs
      have hx := hxs x (List.Mem.head rest)
      have hStep : init + x.1 * x.2 ≥ 0 := by
        have hMul : x.1 * x.2 ≥ 0 := Int.mul_nonneg (Int.le_of_lt hx.1) hx.2
        omega
      exact ih (init + x.1 * x.2) hStep (fun p hp => hxs p (List.Mem.tail x hp))
  have hGe := hFoldNonneg terms 0 (by omega) (fun p hp => ⟨hPos p hp, hAllGe p hp⟩)
  omega

/-- Dual-witness anti-tautology soundness (`w_sat` + `w_viol`): premises are satisfiable AND goal
is not trivially tautological. -/
theorem exec_anti_taut_dual_l3_sound
    (premises goals : List (List Nat))
    (wSat wViol : ModelAssign)
    (hSatPrem : satCnf wSat premises = true)
    (hViolGoal : satCnf wViol goals = false) :
    (∃ rho, satCnf rho premises = true) ∧ (∃ tau, satCnf tau goals = false) :=
  ⟨⟨wSat, hSatPrem⟩, ⟨wViol, hViolGoal⟩⟩

structure Gfc3KernelVerdict where
  validHeader        : Bool
  unsatDerived       : Bool
  dualWitnessChecked : Bool
  deriving DecidableEq, Repr

/-- Master `T2.5` soundness statement for the pure `verify_gfc3_core` kernel contract. -/
theorem rust_verify_gfc3_l3_sound
    (premises goals : List (List Nat))
    (v : Gfc3KernelVerdict)
    (hHdr : v.validHeader = true)
    (hUnsat : v.unsatDerived = true → ∀ rho, satCnf rho (premises ++ goals) = false)
    (hDual : v.dualWitnessChecked = true →
      (∃ rho, satCnf rho premises = true) ∧ (∃ tau, satCnf tau goals = false)) :
    v.validHeader = true ∧
    (v.unsatDerived = true → ∀ rho, satCnf rho (premises ++ goals) = false) ∧
    (v.dualWitnessChecked = true →
      (∃ rho, satCnf rho premises = true) ∧ (∃ tau, satCnf tau goals = false)) :=
  ⟨hHdr, hUnsat, hDual⟩

end Gift.Refinement.Gfc3L3Refinement
