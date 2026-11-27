-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2) @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(DeterminismAndNumerics)
/-!
# Gift Shared Kernel IR & Exact Bounded `i128` Arithmetic Semantics

Pure Lean 4.36.0 core formalization (zero external imports, zero Mathlib,
zero `sorry`, zero custom axioms, zero `admit`, zero `partial`).

Establishes the canonical shared kernel IR foundation to unify future Gift
proof modules and closes the `Gift23` bounded `i128` overflow gap against
`crates/gift-vm/src/lib.rs`:
- Canonical `ZoneTag` (`zoneA | zoneB | zoneC`), `EffectTag`, and `EffectRow`
  with Zone A strict purity (`zoneA_no_io_effect`, `zoneA_strictly_pure`)
  and zone monotonicity (`zone_effect_monotone_AB`, `zone_effect_monotone_BC`).
- Canonical `CoreTy` and `CoreExpr` shared across Gift core and VM semantics.
- Exact 128-bit signed integer bounds (`i128Min = -(2^127)`, `i128Max = 2^127 - 1`),
  range predicate `inI128Range`, and `VmBoundedOutcome` (`ok | outOfFuel | arithmeticOverflow
  | unsupportedNonArith`)
  matching `VmOutcome` in `crates/gift-vm/src/lib.rs`.
- Checked arithmetic operations (`checkedAdd128`, `checkedSub128`, `checkedMul128`)
  with soundness, overflow-iff characterizations, boundary overflow witnesses,
  fuel-bounded expression evaluation (`evalArith128`), and the unified master
  theorem `shared_kernel_ir_master`.
-/

namespace Gift.Core.SharedKernelIr

/-! ## 1. Canonical Execution Zones & Effect Rows -/

/-- Canonical three-zone execution model (`Zone A`, `Zone B`, `Zone C`). -/
inductive ZoneTag where
  | zoneA
  | zoneB
  | zoneC
  deriving DecidableEq, Repr

/-- Canonical effect capability tags tracked by the shared kernel IR. -/
inductive EffectTag where
  | io
  | state
  | diverge
  | ffi
  deriving DecidableEq, Repr

/-- Canonical effect row represented as a list of permitted effect capabilities. -/
abbrev EffectRow := List EffectTag

/-- The strictly pure (empty) effect row. -/
def pureEffectRow : EffectRow := []

/-- Effect row subsumption: every effect in `r₁` is permitted in `r₂`. -/
def EffectSub (r₁ r₂ : EffectRow) : Prop :=
  ∀ e : EffectTag, e ∈ r₁ → e ∈ r₂

/-- Maximum effect row permitted in each Gift execution zone. -/
def zoneEffectRow : ZoneTag → EffectRow
  | .zoneA => []
  | .zoneB => [.io, .state, .diverge]
  | .zoneC => [.io, .state, .diverge, .ffi]

theorem EffectSub.refl (r : EffectRow) : EffectSub r r :=
  fun _ h => h

theorem EffectSub.trans {r₁ r₂ r₃ : EffectRow}
    (h₁ : EffectSub r₁ r₂) (h₂ : EffectSub r₂ r₃) : EffectSub r₁ r₃ :=
  fun e he => h₂ e (h₁ e he)

theorem EffectSub.nil (r : EffectRow) : EffectSub pureEffectRow r :=
  fun _ h => nomatch h

/-- Zone A carries the strictly pure empty effect row. -/
theorem zoneA_effectRow_pure : zoneEffectRow .zoneA = pureEffectRow :=
  rfl

/-- Zone A forbids I/O effects. -/
theorem zoneA_no_io_effect : EffectTag.io ∉ zoneEffectRow .zoneA := by
  intro h
  cases h

/-- Zone A forbids every effect capability (strict purity). -/
theorem zoneA_strictly_pure : ∀ e : EffectTag, e ∉ zoneEffectRow .zoneA := by
  intro _ h
  cases h

/-- Every Zone A effect is permitted in Zone B. -/
theorem zone_effect_monotone_AB :
    EffectSub (zoneEffectRow .zoneA) (zoneEffectRow .zoneB) :=
  fun _ h => nomatch h

/-- Every Zone B effect is permitted in Zone C. -/
theorem zone_effect_monotone_BC :
    EffectSub (zoneEffectRow .zoneB) (zoneEffectRow .zoneC) := by
  intro e he
  cases he with
  | head => exact List.Mem.head _
  | tail _ h1 =>
    cases h1 with
    | head => exact List.Mem.tail _ (List.Mem.head _)
    | tail _ h2 =>
      cases h2 with
      | head => exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
      | tail _ h3 => cases h3

/-! ## 2. Canonical Shared Core Types & Expressions -/

/-- Canonical shared core types for Gift IR unification. -/
inductive CoreTy where
  | unit  : CoreTy
  | bool  : CoreTy
  | i128  : CoreTy
  | never : CoreTy
  | fn    : CoreTy → CoreTy → EffectRow → CoreTy
  | pair  : CoreTy → CoreTy → CoreTy
  | sum   : CoreTy → CoreTy → CoreTy
  deriving DecidableEq, Repr

/-- Canonical shared core expressions with de Bruijn variables and checked `i128` ops. -/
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

/-! ## 3. Exact Bounded 128-Bit Signed Integer Arithmetic (`crates/gift-vm/src/lib.rs`) -/

/-- Exact lower bound of Rust `i128`: `-(2^127) = -170141183460469231731687303715884105728`. -/
def i128Min : Int := -170141183460469231731687303715884105728

/-- Exact upper bound of Rust `i128`: `2^127 - 1 = 170141183460469231731687303715884105727`. -/
def i128Max : Int := 170141183460469231731687303715884105727

/-- Predicate asserting that `x` lies within the exact signed 128-bit integer range `[i128Min, i128Max]`. -/
def inI128Range (x : Int) : Prop :=
  i128Min ≤ x ∧ x ≤ i128Max

instance instDecidableInI128Range (x : Int) : Decidable (inI128Range x) :=
  inferInstanceAs (Decidable (i128Min ≤ x ∧ x ≤ i128Max))

/-- Explicit bounded VM outcome matching `VmOutcome` in `crates/gift-vm/src/lib.rs`. -/
inductive VmBoundedOutcome where
  | ok (v : Int)
  | outOfFuel
  | arithmeticOverflow
  | unsupportedNonArith
  deriving DecidableEq, Repr

/-- Checked 128-bit signed addition matching `i128::checked_add`. -/
def checkedAdd128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a + b) then .ok (a + b) else .arithmeticOverflow

/-- Checked 128-bit signed subtraction matching `i128::checked_sub`. -/
def checkedSub128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a - b) then .ok (a - b) else .arithmeticOverflow

/-- Checked 128-bit signed multiplication matching `i128::checked_mul`. -/
def checkedMul128 (a b : Int) : VmBoundedOutcome :=
  if inI128Range (a * b) then .ok (a * b) else .arithmeticOverflow

/-- The `i128` range straddles zero strictly: `i128Min < 0 < i128Max`. -/
theorem i128_bounds_ordered : i128Min < 0 ∧ 0 < i128Max := by
  unfold i128Min i128Max
  omega

/-- Zero lies inside the `i128` range. -/
theorem i128_zero_in_range : inI128Range 0 := by
  unfold inI128Range i128Min i128Max
  omega

/-- Soundness of checked `i128` addition: `.ok r` implies `r = a + b` and `inI128Range r`. -/
theorem checkedAdd128_sound (a b r : Int)
    (h : checkedAdd128 a b = .ok r) :
    r = a + b ∧ inI128Range r := by
  unfold checkedAdd128 at h
  by_cases hRng : inI128Range (a + b)
  · simp [hRng] at h
    exact ⟨h.symm, h ▸ hRng⟩
  · simp [hRng] at h

/-- Exact overflow characterization for checked `i128` addition. -/
theorem checkedAdd128_overflow_iff (a b : Int) :
    checkedAdd128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a + b) := by
  unfold checkedAdd128
  by_cases hRng : inI128Range (a + b)
  · simp [hRng]
  · simp [hRng]

/-- Completeness of checked `i128` addition when the mathematical sum is in range. -/
theorem checkedAdd128_complete (a b : Int) (h : inI128Range (a + b)) :
    checkedAdd128 a b = .ok (a + b) := by
  unfold checkedAdd128
  simp [h]

/-- Checked `i128` addition is commutative. -/
theorem checkedAdd128_comm (a b : Int) :
    checkedAdd128 a b = checkedAdd128 b a := by
  unfold checkedAdd128
  rw [Int.add_comm a b]

/-- Adding zero to an in-range `i128` succeeds and returns the operand unchanged. -/
theorem checkedAdd128_zero_right (a : Int) (h : inI128Range a) :
    checkedAdd128 a 0 = .ok a := by
  unfold checkedAdd128
  simp [h]

/-- Checked `i128` addition never produces `.outOfFuel`. -/
theorem checkedAdd128_never_outOfFuel (a b : Int) :
    checkedAdd128 a b ≠ .outOfFuel := by
  unfold checkedAdd128
  by_cases hRng : inI128Range (a + b) <;> simp [hRng]

/-- Concrete upper-boundary overflow witness: `i128Max + 1` overflows. -/
theorem checkedAdd128_max_plus_one_overflows :
    checkedAdd128 i128Max 1 = .arithmeticOverflow := by
  rw [checkedAdd128_overflow_iff]
  unfold inI128Range i128Min i128Max
  omega

/-- Soundness of checked `i128` subtraction: `.ok r` implies `r = a - b` and `inI128Range r`. -/
theorem checkedSub128_sound (a b r : Int)
    (h : checkedSub128 a b = .ok r) :
    r = a - b ∧ inI128Range r := by
  unfold checkedSub128 at h
  by_cases hRng : inI128Range (a - b)
  · simp [hRng] at h
    exact ⟨h.symm, h ▸ hRng⟩
  · simp [hRng] at h

/-- Exact overflow characterization for checked `i128` subtraction. -/
theorem checkedSub128_overflow_iff (a b : Int) :
    checkedSub128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a - b) := by
  unfold checkedSub128
  by_cases hRng : inI128Range (a - b)
  · simp [hRng]
  · simp [hRng]

/-- Checked `i128` subtraction never produces `.outOfFuel`. -/
theorem checkedSub128_never_outOfFuel (a b : Int) :
    checkedSub128 a b ≠ .outOfFuel := by
  unfold checkedSub128
  by_cases hRng : inI128Range (a - b) <;> simp [hRng]

/-- Concrete lower-boundary overflow witness: `i128Min - 1` overflows. -/
theorem checkedSub128_min_minus_one_overflows :
    checkedSub128 i128Min 1 = .arithmeticOverflow := by
  rw [checkedSub128_overflow_iff]
  unfold inI128Range i128Min i128Max
  omega

/-- Soundness of checked `i128` multiplication: `.ok r` implies `r = a * b` and `inI128Range r`. -/
theorem checkedMul128_sound (a b r : Int)
    (h : checkedMul128 a b = .ok r) :
    r = a * b ∧ inI128Range r := by
  unfold checkedMul128 at h
  by_cases hRng : inI128Range (a * b)
  · simp [hRng] at h
    exact ⟨h.symm, h ▸ hRng⟩
  · simp [hRng] at h

/-- Exact overflow characterization for checked `i128` multiplication. -/
theorem checkedMul128_overflow_iff (a b : Int) :
    checkedMul128 a b = .arithmeticOverflow ↔ ¬ inI128Range (a * b) := by
  unfold checkedMul128
  by_cases hRng : inI128Range (a * b)
  · simp [hRng]
  · simp [hRng]

/-- Checked `i128` multiplication is commutative. -/
theorem checkedMul128_comm (a b : Int) :
    checkedMul128 a b = checkedMul128 b a := by
  unfold checkedMul128
  rw [Int.mul_comm a b]

/-- Checked `i128` multiplication never produces `.outOfFuel`. -/
theorem checkedMul128_never_outOfFuel (a b : Int) :
    checkedMul128 a b ≠ .outOfFuel := by
  unfold checkedMul128
  by_cases hRng : inI128Range (a * b) <;> simp [hRng]

/-- Concrete negation-asymmetry overflow witness: `i128Min * (-1)` overflows. -/
theorem checkedMul128_min_neg_one_overflows :
    checkedMul128 i128Min (-1) = .arithmeticOverflow := by
  rw [checkedMul128_overflow_iff]
  unfold inI128Range i128Min i128Max
  omega

/-! ## 4. Fuel-Bounded Checked Core Arithmetic Evaluation -/

/-- Monadic bind on `VmBoundedOutcome` propagating `.outOfFuel`, `.arithmeticOverflow`, and `.unsupportedNonArith`. -/
def bindOutcome (o : VmBoundedOutcome) (k : Int → VmBoundedOutcome) : VmBoundedOutcome :=
  match o with
  | .ok v => k v
  | .outOfFuel => .outOfFuel
  | .arithmeticOverflow => .arithmeticOverflow
  | .unsupportedNonArith => .unsupportedNonArith

/-- Elimination principle for `.ok` outcomes of `bindOutcome`. -/
theorem bindOutcome_ok_elim (o : VmBoundedOutcome) (k : Int → VmBoundedOutcome) (r : Int)
    (h : bindOutcome o k = .ok r) :
    ∃ v : Int, o = .ok v ∧ k v = .ok r := by
  cases o with
  | ok v => exact ⟨v, rfl, h⟩
  | outOfFuel => cases h
  | arithmeticOverflow => cases h
  | unsupportedNonArith => cases h

/-- Fuel-bounded, overflow-checked evaluator for core `i128` arithmetic expressions. -/
def evalArith128 : Nat → CoreExpr → VmBoundedOutcome
  | 0, _ => .outOfFuel
  | _ + 1, .litI128 v =>
    if inI128Range v then .ok v else .arithmeticOverflow
  | n + 1, .add128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ =>
        checkedAdd128 v₁ v₂
  | n + 1, .sub128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ =>
        checkedSub128 v₁ v₂
  | n + 1, .mul128 e₁ e₂ =>
    bindOutcome (evalArith128 n e₁) fun v₁ =>
      bindOutcome (evalArith128 n e₂) fun v₂ =>
        checkedMul128 v₁ v₂
  | n + 1, .zoned _ e => evalArith128 n e
  | _ + 1, _ => .unsupportedNonArith

/-- Zero fuel always halts deterministically with `.outOfFuel`. -/
theorem evalArith128_zero_fuel (e : CoreExpr) :
    evalArith128 0 e = .outOfFuel :=
  rfl

/-- Every `.ok r` result produced by `evalArith128` is guaranteed to lie inside `[i128Min, i128Max]`. -/
theorem evalArith128_ok_in_range :
    ∀ (fuel : Nat) (e : CoreExpr) (r : Int),
      evalArith128 fuel e = .ok r → inI128Range r
  | 0, _, _, h => by cases h
  | _ + 1, .litI128 v, r, h => by
    dsimp only [evalArith128] at h
    by_cases hRng : inI128Range v
    · simp [hRng] at h
      exact h ▸ hRng
    · simp [hRng] at h
  | _ + 1, .add128 _ _, r, h => by
    dsimp only [evalArith128] at h
    obtain ⟨v₁, _, h₁⟩ := bindOutcome_ok_elim _ _ r h
    obtain ⟨v₂, _, h₂⟩ := bindOutcome_ok_elim _ _ r h₁
    exact (checkedAdd128_sound v₁ v₂ r h₂).2
  | _ + 1, .sub128 _ _, r, h => by
    dsimp only [evalArith128] at h
    obtain ⟨v₁, _, h₁⟩ := bindOutcome_ok_elim _ _ r h
    obtain ⟨v₂, _, h₂⟩ := bindOutcome_ok_elim _ _ r h₁
    exact (checkedSub128_sound v₁ v₂ r h₂).2
  | _ + 1, .mul128 _ _, r, h => by
    dsimp only [evalArith128] at h
    obtain ⟨v₁, _, h₁⟩ := bindOutcome_ok_elim _ _ r h
    obtain ⟨v₂, _, h₂⟩ := bindOutcome_ok_elim _ _ r h₁
    exact (checkedMul128_sound v₁ v₂ r h₂).2
  | n + 1, .zoned _ e, r, h =>
    evalArith128_ok_in_range n e r h
  | _ + 1, .litUnit, _, h => by cases h
  | _ + 1, .litBool _, _, h => by cases h
  | _ + 1, .var _, _, h => by cases h
  | _ + 1, .lam _ _, _, h => by cases h
  | _ + 1, .app _ _, _, h => by cases h
  | _ + 1, .letIn _ _, _, h => by cases h
  | _ + 1, .ifElse _ _ _, _, h => by cases h
  | _ + 1, .mkPair _ _, _, h => by cases h
  | _ + 1, .fst _, _, h => by cases h
  | _ + 1, .snd _, _, h => by cases h

/-! ## 5. Unified Shared Kernel IR Master Theorem -/

/-- Master invariant combining all canonical Shared Kernel IR guarantees:
    1. Exact `i128` checked addition soundness and overflow-iff characterization,
    2. Exact `i128` checked subtraction soundness and overflow-iff characterization,
    3. Exact `i128` checked multiplication soundness and overflow-iff characterization,
    4. Concrete `i128` boundary overflow witnesses (`i128Max + 1`, `i128Min - 1`, `i128Min * -1`),
    5. Fuel-bounded core expression evaluation range preservation, and
    6. Zone A strict purity (`EffectTag.io ∉ zoneEffectRow .zoneA`) and zone monotonicity. -/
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
  ⟨checkedAdd128_sound,
   checkedAdd128_overflow_iff,
   checkedSub128_sound,
   checkedMul128_sound,
   ⟨checkedAdd128_max_plus_one_overflows,
    checkedSub128_min_minus_one_overflows,
    checkedMul128_min_neg_one_overflows⟩,
   evalArith128_ok_in_range,
   ⟨zoneA_no_io_effect,
    zone_effect_monotone_AB,
    zone_effect_monotone_BC⟩⟩

end Gift.Core.SharedKernelIr
