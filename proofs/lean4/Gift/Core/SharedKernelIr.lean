-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M2) @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(DeterminismAndNumerics)
/-! Shared Kernel IR & exact bounded `i128` arithmetic semantics (`crates/gift-vm/src/lib.rs`). -/

namespace Gift.Core.SharedKernelIr

-- 1. Canonical Execution Zones & Effect Rows

inductive ZoneTag where
  | zoneA
  | zoneB
  | zoneC
  deriving DecidableEq, Repr

inductive EffectTag where
  | io
  | state
  | diverge
  | ffi
  deriving DecidableEq, Repr

abbrev EffectRow := List EffectTag
def pureEffectRow : EffectRow := []
def EffectSub (r₁ r₂ : EffectRow) : Prop := ∀ e : EffectTag, e ∈ r₁ → e ∈ r₂

def zoneEffectRow : ZoneTag → EffectRow
  | .zoneA => []
  | .zoneB => [.io, .state, .diverge]
  | .zoneC => [.io, .state, .diverge, .ffi]

theorem EffectSub.refl (r : EffectRow) : EffectSub r r := fun _ h => h

theorem EffectSub.trans {r₁ r₂ r₃ : EffectRow}
    (h₁ : EffectSub r₁ r₂) (h₂ : EffectSub r₂ r₃) : EffectSub r₁ r₃ :=
  fun e he => h₂ e (h₁ e he)

theorem EffectSub.nil (r : EffectRow) : EffectSub pureEffectRow r := fun _ h => nomatch h
theorem zoneA_effectRow_pure : zoneEffectRow .zoneA = pureEffectRow := rfl
theorem zoneA_no_io_effect : EffectTag.io ∉ zoneEffectRow .zoneA := fun h => nomatch h
theorem zoneA_strictly_pure : ∀ e : EffectTag, e ∉ zoneEffectRow .zoneA := fun _ h => nomatch h

theorem zone_effect_monotone_AB :
    EffectSub (zoneEffectRow .zoneA) (zoneEffectRow .zoneB) :=
  fun _ h => nomatch h

theorem zone_effect_monotone_BC :
    EffectSub (zoneEffectRow .zoneB) (zoneEffectRow .zoneC) := by
  intro e
  cases e <;> decide

-- 2. Canonical Shared Core Types & Expressions

inductive CoreTy where
  | unit
  | bool
  | i128
  | never
  | fn    : CoreTy → CoreTy → EffectRow → CoreTy
  | pair  : CoreTy → CoreTy → CoreTy
  | sum   : CoreTy → CoreTy → CoreTy
  deriving DecidableEq, Repr

inductive CoreExpr where
  | litUnit : CoreExpr
  | litBool : Bool → CoreExpr
  | litI128 : Int → CoreExpr
  | var     : Nat → CoreExpr
  | lam     : CoreTy → CoreExpr → CoreExpr
  | app     : CoreExpr → CoreExpr → CoreExpr
  | letIn   : CoreExpr → CoreExpr → CoreExpr
  | add128  : CoreExpr → CoreExpr → CoreExpr
  | sub128  : CoreExpr → CoreExpr → CoreExpr
  | mul128  : CoreExpr → CoreExpr → CoreExpr
  | ifElse  : CoreExpr → CoreExpr → CoreExpr → CoreExpr
  | mkPair  : CoreExpr → CoreExpr → CoreExpr
  | fst     : CoreExpr → CoreExpr
  | snd     : CoreExpr → CoreExpr
  | zoned   : ZoneTag → CoreExpr → CoreExpr
  deriving DecidableEq, Repr

-- 3. Exact Bounded 128-Bit Signed Integer Arithmetic

def i128Min : Int := -170141183460469231731687303715884105728
def i128Max : Int := 170141183460469231731687303715884105727
def inI128Range (x : Int) : Prop := i128Min ≤ x ∧ x ≤ i128Max

instance instDecidableInI128Range (x : Int) : Decidable (inI128Range x) :=
  inferInstanceAs (Decidable (i128Min ≤ x ∧ x ≤ i128Max))

inductive VmBoundedOutcome where
  | ok (v : Int)
  | outOfFuel
  | arithmeticOverflow
  | unsupportedNonArith
  deriving DecidableEq, Repr

def checkedAdd128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a + b) then .ok (a + b) else .arithmeticOverflow

def checkedSub128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a - b) then .ok (a - b) else .arithmeticOverflow

def checkedMul128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a * b) then .ok (a * b) else .arithmeticOverflow

private theorem checkedOp_sound (v r : Int)
    (h : (if inI128Range v then VmBoundedOutcome.ok v else .arithmeticOverflow) = .ok r) :
    r = v ∧ inI128Range r := by
  by_cases hRng : inI128Range v
  · simp [hRng] at h; exact ⟨h.symm, h ▸ hRng⟩
  · simp [hRng] at h

private theorem checkedOp_overflow_iff (v : Int) :
    (if inI128Range v then VmBoundedOutcome.ok v else .arithmeticOverflow) =
      .arithmeticOverflow ↔ ¬ inI128Range v := by
  by_cases hRng : inI128Range v <;> simp [hRng]

private theorem checkedOp_never_outOfFuel (v : Int) :
    (if inI128Range v then VmBoundedOutcome.ok v else .arithmeticOverflow) ≠ .outOfFuel := by
  by_cases hRng : inI128Range v <;> simp [hRng]

theorem i128_bounds_ordered : i128Min < 0 ∧ 0 < i128Max := by unfold i128Min i128Max; omega
theorem i128_zero_in_range : inI128Range 0 := by unfold inI128Range i128Min i128Max; omega

theorem checkedAdd128_sound (a b r : Int) (h : checkedAdd128 a b = .ok r) :
    r = a + b ∧ inI128Range r :=
  checkedOp_sound (a + b) r h

theorem checkedAdd128_overflow_iff (a b : Int) :
    checkedAdd128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a + b) :=
  checkedOp_overflow_iff (a + b)

theorem checkedAdd128_complete (a b : Int) (h : inI128Range (a + b)) :
    checkedAdd128 a b = .ok (a + b) := by
  unfold checkedAdd128
  simp [h]

theorem checkedAdd128_comm (a b : Int) : checkedAdd128 a b = checkedAdd128 b a := by
  unfold checkedAdd128
  rw [Int.add_comm a b]

theorem checkedAdd128_zero_right (a : Int) (h : inI128Range a) :
    checkedAdd128 a 0 = .ok a := by
  unfold checkedAdd128
  simp [h]

theorem checkedAdd128_never_outOfFuel (a b : Int) : checkedAdd128 a b ≠ .outOfFuel :=
  checkedOp_never_outOfFuel (a + b)

theorem checkedAdd128_max_plus_one_overflows : checkedAdd128 i128Max 1 = .arithmeticOverflow := by
  rw [checkedAdd128_overflow_iff]; unfold inI128Range i128Min i128Max; omega

theorem checkedSub128_sound (a b r : Int) (h : checkedSub128 a b = .ok r) :
    r = a - b ∧ inI128Range r :=
  checkedOp_sound (a - b) r h

theorem checkedSub128_overflow_iff (a b : Int) :
    checkedSub128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a - b) :=
  checkedOp_overflow_iff (a - b)

theorem checkedSub128_never_outOfFuel (a b : Int) : checkedSub128 a b ≠ .outOfFuel :=
  checkedOp_never_outOfFuel (a - b)

theorem checkedSub128_min_minus_one_overflows : checkedSub128 i128Min 1 = .arithmeticOverflow := by
  rw [checkedSub128_overflow_iff]; unfold inI128Range i128Min i128Max; omega

theorem checkedMul128_sound (a b r : Int) (h : checkedMul128 a b = .ok r) :
    r = a * b ∧ inI128Range r :=
  checkedOp_sound (a * b) r h

theorem checkedMul128_overflow_iff (a b : Int) :
    checkedMul128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a * b) :=
  checkedOp_overflow_iff (a * b)

theorem checkedMul128_comm (a b : Int) : checkedMul128 a b = checkedMul128 b a := by
  unfold checkedMul128
  rw [Int.mul_comm a b]

theorem checkedMul128_never_outOfFuel (a b : Int) : checkedMul128 a b ≠ .outOfFuel :=
  checkedOp_never_outOfFuel (a * b)

theorem checkedMul128_min_neg_one_overflows : checkedMul128 i128Min (-1) = .arithmeticOverflow := by
  rw [checkedMul128_overflow_iff]; unfold inI128Range i128Min i128Max; omega

-- 4. Fuel-Bounded Checked Core Arithmetic Evaluation

def bindOutcome (o : VmBoundedOutcome) (k : Int → VmBoundedOutcome) : VmBoundedOutcome :=
  match o with
  | .ok v => k v
  | .outOfFuel => .outOfFuel
  | .arithmeticOverflow => .arithmeticOverflow
  | .unsupportedNonArith => .unsupportedNonArith

theorem bindOutcome_ok_elim (o : VmBoundedOutcome) (k : Int → VmBoundedOutcome) (r : Int)
    (h : bindOutcome o k = .ok r) :
    ∃ v : Int, o = .ok v ∧ k v = .ok r := by
  cases o with
  | ok v => exact ⟨v, rfl, h⟩
  | _ => cases h

def evalArith128 : Nat → CoreExpr → VmBoundedOutcome
  | 0, _ => .outOfFuel
  | _ + 1, .litI128 v => if inI128Range v then .ok v else .arithmeticOverflow
  | n + 1, .add128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ => checkedAdd128 v₁ v₂
  | n + 1, .sub128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ => checkedSub128 v₁ v₂
  | n + 1, .mul128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ => checkedMul128 v₁ v₂
  | n + 1, .zoned _ e => evalArith128 n e
  | _ + 1, _ => .unsupportedNonArith

theorem evalArith128_zero_fuel (e : CoreExpr) : evalArith128 0 e = .outOfFuel := rfl

private theorem bind2_ok_in_range (op : Int → Int → VmBoundedOutcome)
    {o₁ o₂ : VmBoundedOutcome} {r : Int}
    (hop : ∀ a b, op a b = .ok r → inI128Range r)
    (h : bindOutcome o₁ (fun v₁ => bindOutcome o₂ (fun v₂ => op v₁ v₂)) = .ok r) :
    inI128Range r := by
  obtain ⟨v₁, _, h₁⟩ := bindOutcome_ok_elim _ _ r h
  obtain ⟨v₂, _, h₂⟩ := bindOutcome_ok_elim _ _ r h₁
  exact hop v₁ v₂ h₂

theorem evalArith128_ok_in_range :
    ∀ (fuel : Nat) (e : CoreExpr) (r : Int),
      evalArith128 fuel e = .ok r → inI128Range r := by
  intro fuel
  induction fuel with
  | zero => intro _ _ h; cases h
  | succ _ ih =>
    intro e r h
    cases e with
    | litI128 v => exact (checkedOp_sound v r h).2
    | add128 _ _ =>
      exact bind2_ok_in_range checkedAdd128 (fun a b h' => (checkedAdd128_sound a b r h').2) h
    | sub128 _ _ =>
      exact bind2_ok_in_range checkedSub128 (fun a b h' => (checkedSub128_sound a b r h').2) h
    | mul128 _ _ =>
      exact bind2_ok_in_range checkedMul128 (fun a b h' => (checkedMul128_sound a b r h').2) h
    | zoned _ e' => exact ih e' r h
    | _ => cases h

-- 5. Unified Shared Kernel IR Master Theorem

theorem shared_kernel_ir_master :
    (∀ a b r : Int, checkedAdd128 a b = .ok r → r = a + b ∧ inI128Range r) ∧
    (∀ a b : Int, checkedAdd128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a + b)) ∧
    (∀ a b r : Int, checkedSub128 a b = .ok r → r = a - b ∧ inI128Range r) ∧
    (∀ a b r : Int, checkedMul128 a b = .ok r → r = a * b ∧ inI128Range r) ∧
    (checkedAdd128 i128Max 1 = .arithmeticOverflow ∧
      checkedSub128 i128Min 1 = .arithmeticOverflow ∧
      checkedMul128 i128Min (-1) = .arithmeticOverflow) ∧
    (∀ (fuel : Nat) (e : CoreExpr) (r : Int),
      evalArith128 fuel e = .ok r → inI128Range r) ∧
    (EffectTag.io ∉ zoneEffectRow .zoneA ∧
      EffectSub (zoneEffectRow .zoneA) (zoneEffectRow .zoneB) ∧
      EffectSub (zoneEffectRow .zoneB) (zoneEffectRow .zoneC)) :=
  ⟨checkedAdd128_sound, checkedAdd128_overflow_iff, checkedSub128_sound, checkedMul128_sound,
   ⟨checkedAdd128_max_plus_one_overflows, checkedSub128_min_minus_one_overflows,
     checkedMul128_min_neg_one_overflows⟩,
   evalArith128_ok_in_range, ⟨zoneA_no_io_effect, zone_effect_monotone_AB, zone_effect_monotone_BC⟩⟩

end Gift.Core.SharedKernelIr
