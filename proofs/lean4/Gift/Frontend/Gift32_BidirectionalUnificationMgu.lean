-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-
  Gift32_BidirectionalUnificationMgu.lean
  Pure Lean 4.36.0 (zero Mathlib, zero sorry, zero custom axioms)

  Formal verification of Damas-Milner / Robinson First-Order Type Unification
  Soundness, Occurs-Check Impossibility (Acyclicity / Termination Guard),
  Most-General Unifier (MGU) Property, Constraint-List Solver Soundness & MGU,
  and Bidirectional Type Inference Substitution Stability for Gift's `gift-v1-frontend`.
-/

namespace Gift32

-- ============================================================================
-- Section 1: First-Order Types, Size Metric, and Occurs Check
-- ============================================================================

/-- First-order monomorphic types with type variables, base types, and arrows. -/
inductive UTy where
  | tVar  : Nat → UTy
  | tInt  : UTy
  | tBool : UTy
  | tArr  : UTy → UTy → UTy
  deriving DecidableEq, Repr

/-- Structural size of a type (strictly positive for every type). -/
def UTy.size : UTy → Nat
  | .tVar _   => 1
  | .tInt     => 1
  | .tBool    => 1
  | .tArr a b => 1 + a.size + b.size

theorem UTy.size_pos (t : UTy) : 1 ≤ t.size := by
  cases t <;> simp [UTy.size] <;> omega

/-- Decidable occurs-check predicate: does variable `x` occur in type `t`? -/
def occurs (x : Nat) : UTy → Bool
  | .tVar y   => x == y
  | .tInt     => false
  | .tBool    => false
  | .tArr a b => occurs x a || occurs x b

-- ============================================================================
-- Section 2: Type Substitutions and Algebraic Laws
-- ============================================================================

/-- Total substitution mapping type variable indices to types. -/
abbrev Subst := Nat → UTy

/-- Identity substitution. -/
def idSubst : Subst := fun x => .tVar x

/-- Singleton substitution `[x ↦ t]`. -/
def singleSubst (x : Nat) (t : UTy) : Subst :=
  fun y => if y == x then t else .tVar y

/-- Homomorphic application of a substitution to a type. -/
def applySubst (s : Subst) : UTy → UTy
  | .tVar x   => s x
  | .tInt     => .tInt
  | .tBool    => .tBool
  | .tArr a b => .tArr (applySubst s a) (applySubst s b)

/-- Composition of substitutions: `(compSubst s₂ s₁)(x) = s₂(s₁(x))`. -/
def compSubst (s₂ s₁ : Subst) : Subst :=
  fun x => applySubst s₂ (s₁ x)

theorem applySubst_id (t : UTy) : applySubst idSubst t = t := by
  induction t with
  | tVar x => rfl
  | tInt => rfl
  | tBool => rfl
  | tArr a b iha ihb => simp [applySubst, iha, ihb]

theorem applySubst_comp (s₂ s₁ : Subst) (t : UTy) :
    applySubst (compSubst s₂ s₁) t = applySubst s₂ (applySubst s₁ t) := by
  induction t with
  | tVar x => rfl
  | tInt => rfl
  | tBool => rfl
  | tArr a b iha ihb => simp [applySubst, iha, ihb]

theorem applySubst_comp_assoc (s₃ s₂ s₁ : Subst) (t : UTy) :
    applySubst (compSubst s₃ (compSubst s₂ s₁)) t =
    applySubst (compSubst (compSubst s₃ s₂) s₁) t := by
  simp [applySubst_comp]

theorem applySubst_eq_of_var (s₁ s₂ : Subst)
    (h : ∀ x, applySubst s₁ (.tVar x) = applySubst s₂ (.tVar x)) (t : UTy) :
    applySubst s₁ t = applySubst s₂ t := by
  induction t with
  | tVar x => exact h x
  | tInt => rfl
  | tBool => rfl
  | tArr a b iha ihb => simp [applySubst, iha, ihb]

theorem applySubst_factor_of_var (s r u : Subst)
    (h : ∀ x, applySubst s (.tVar x) = applySubst r (applySubst u (.tVar x))) (t : UTy) :
    applySubst s t = applySubst r (applySubst u t) := by
  rw [← applySubst_comp]
  exact applySubst_eq_of_var s (compSubst r u) (fun x => by rw [applySubst_comp]; exact h x) t

theorem applySubst_single_var_eq (x : Nat) (u : UTy) :
    applySubst (singleSubst x u) (.tVar x) = u := by
  simp [applySubst, singleSubst]

theorem applySubst_single_var_ne (x y : Nat) (u : UTy) (h : y ≠ x) :
    applySubst (singleSubst x u) (.tVar y) = .tVar y := by
  have hbeq : (y == x) = false := beq_false_of_ne h
  simp [applySubst, singleSubst, hbeq]

theorem applySubst_single_not_occurs (x : Nat) (u t : UTy) (h : occurs x t = false) :
    applySubst (singleSubst x u) t = t := by
  induction t with
  | tVar y =>
    simp only [occurs, beq_eq_false_iff_ne] at h
    exact applySubst_single_var_ne x y u (Ne.symm h)
  | tInt => rfl
  | tBool => rfl
  | tArr a b iha ihb =>
    simp only [occurs, Bool.or_eq_false_iff] at h
    simp [applySubst, iha h.1, ihb h.2]

theorem singleSubst_idempotent (x : Nat) (u : UTy) (h : occurs x u = false) (t : UTy) :
    applySubst (singleSubst x u) (applySubst (singleSubst x u) t) =
    applySubst (singleSubst x u) t := by
  induction t with
  | tVar y =>
    by_cases hyx : y = x
    · subst hyx
      rw [applySubst_single_var_eq]
      exact applySubst_single_not_occurs y u u h
    · rw [applySubst_single_var_ne x y u hyx, applySubst_single_var_ne x y u hyx]
  | tInt => rfl
  | tBool => rfl
  | tArr a b iha ihb => simp [applySubst, iha, ihb]

-- ============================================================================
-- Section 3: Unifiers, Most-General Unifiers, and Occurs-Check Impossibility
-- ============================================================================

/-- Substitution `s` unifies `t₁` and `t₂` iff `s(t₁) = s(t₂)`. -/
def Unifies (s : Subst) (t₁ t₂ : UTy) : Prop :=
  applySubst s t₁ = applySubst s t₂

/-- `u` is a Most-General Unifier (MGU) of `t₁` and `t₂`. -/
def IsMgu (u : Subst) (t₁ t₂ : UTy) : Prop :=
  Unifies u t₁ t₂ ∧
  ∀ s, Unifies s t₁ t₂ → ∃ r, ∀ x, applySubst s (.tVar x) = applySubst r (applySubst u (.tVar x))

theorem unifies_refl (s : Subst) (t : UTy) : Unifies s t t := rfl

theorem unifies_symm {s : Subst} {t₁ t₂ : UTy} (h : Unifies s t₁ t₂) : Unifies s t₂ t₁ :=
  h.symm

theorem unifies_trans {s : Subst} {t₁ t₂ t₃ : UTy}
    (h₁ : Unifies s t₁ t₂) (h₂ : Unifies s t₂ t₃) : Unifies s t₁ t₃ :=
  h₁.trans h₂

theorem unifies_comp {s₁ s₂ : Subst} {t₁ t₂ : UTy} (h : Unifies s₁ t₁ t₂) :
    Unifies (compSubst s₂ s₁) t₁ t₂ := by
  unfold Unifies at *
  rw [applySubst_comp, applySubst_comp, h]

/-- If `x` occurs in `t`, then `size (s x) ≤ size (applySubst s t)`. -/
theorem occurs_size_le (s : Subst) (x : Nat) (t : UTy) (h : occurs x t = true) :
    (s x).size ≤ (applySubst s t).size := by
  induction t with
  | tVar y =>
    simp only [occurs, beq_iff_eq] at h
    subst h
    simp [applySubst]
  | tInt => simp [occurs] at h
  | tBool => simp [occurs] at h
  | tArr a b iha ihb =>
    simp only [occurs, Bool.or_eq_true] at h
    simp only [applySubst, UTy.size]
    cases h with
    | inl ha =>
      have := iha ha
      omega
    | inr hb =>
      have := ihb hb
      omega

/-- Strict size inequality when `x` occurs strictly inside `t` (`t ≠ tVar x`). -/
theorem occurs_strict_size_lt (s : Subst) (x : Nat) (t : UTy)
    (hoc : occurs x t = true) (hne : t ≠ .tVar x) :
    (s x).size < (applySubst s t).size := by
  cases t with
  | tVar y =>
    simp only [occurs, beq_iff_eq] at hoc
    subst hoc
    exact absurd rfl hne
  | tInt => simp [occurs] at hoc
  | tBool => simp [occurs] at hoc
  | tArr a b =>
    simp only [occurs, Bool.or_eq_true] at hoc
    simp only [applySubst, UTy.size]
    cases hoc with
    | inl ha =>
      have := occurs_size_le s x a ha
      omega
    | inr hb =>
      have := occurs_size_le s x b hb
      omega

/-- **Occurs-Check Unsatisfiability Theorem**:
    If `x` occurs in `t` and `t ≠ tVar x`, NO finite substitution `s` can unify `tVar x` and `t`.
    Prevents infinite cyclic types in `gift-v1-frontend`. -/
theorem occurs_check_unsat (x : Nat) (t : UTy)
    (hoc : occurs x t = true) (hne : t ≠ .tVar x) :
    ∀ s : Subst, ¬ Unifies s (.tVar x) t := by
  intro s hunif
  have hlt : (s x).size < (applySubst s t).size := occurs_strict_size_lt s x t hoc hne
  have heq : (s x).size = (applySubst s t).size := congrArg UTy.size hunif
  omega

theorem occurs_check_unsat_symm (x : Nat) (t : UTy)
    (hoc : occurs x t = true) (hne : t ≠ .tVar x) :
    ∀ s : Subst, ¬ Unifies s t (.tVar x) := by
  intro s hunif
  exact occurs_check_unsat x t hoc hne s hunif.symm

/-- Structural mismatch unsatisfiability lemmas. -/
theorem conflict_int_bool_unsat (s : Subst) : ¬ Unifies s .tInt .tBool := by
  intro h; simp [Unifies, applySubst] at h

theorem conflict_int_arr_unsat (s : Subst) (a b : UTy) : ¬ Unifies s .tInt (.tArr a b) := by
  intro h; simp [Unifies, applySubst] at h

theorem conflict_bool_arr_unsat (s : Subst) (a b : UTy) : ¬ Unifies s .tBool (.tArr a b) := by
  intro h; simp [Unifies, applySubst] at h

-- ============================================================================
-- Section 4: Executable Robinson Unification Algorithm with Occurs Check
-- ============================================================================

/-- Fuel-indexed Robinson unification algorithm with occurs check. -/
def unify : Nat → UTy → UTy → Option Subst
  | 0, _, _ => none
  | fuel + 1, t₁, t₂ =>
    match t₁, t₂ with
    | .tInt, .tInt => some idSubst
    | .tBool, .tBool => some idSubst
    | .tVar x, .tVar y =>
      if x == y then some idSubst
      else some (singleSubst x (.tVar y))
    | .tVar x, t =>
      if occurs x t then none
      else some (singleSubst x t)
    | t, .tVar x =>
      if occurs x t then none
      else some (singleSubst x t)
    | .tArr a₁ b₁, .tArr a₂ b₂ =>
      match unify fuel a₁ a₂ with
      | none => none
      | some s₁ =>
        match unify fuel (applySubst s₁ b₁) (applySubst s₁ b₂) with
        | none => none
        | some s₂ => some (compSubst s₂ s₁)
    | _, _ => none

/-- Helper: single substitution `[x ↦ t]` unifies `tVar x` and `t` when `occurs x t = false`. -/
theorem singleSubst_unifies (x : Nat) (t : UTy) (h : occurs x t = false) :
    Unifies (singleSubst x t) (.tVar x) t := by
  unfold Unifies
  rw [applySubst_single_var_eq, applySubst_single_not_occurs x t t h]

/-- Helper: single substitution `[x ↦ t]` is an MGU of `(tVar x, t)` when `occurs x t = false`. -/
theorem singleSubst_isMgu (x : Nat) (t : UTy) (h : occurs x t = false) :
    IsMgu (singleSubst x t) (.tVar x) t := by
  refine ⟨singleSubst_unifies x t h, ?_⟩
  intro s hs
  refine ⟨s, ?_⟩
  intro z
  by_cases hzx : z = x
  · subst hzx
    rw [applySubst_single_var_eq]
    exact hs
  · rw [applySubst_single_var_ne x z t hzx]

/-- Helper: `idSubst` is an MGU of `(t, t)`. -/
theorem idSubst_isMgu (t : UTy) : IsMgu idSubst t t := by
  refine ⟨rfl, ?_⟩
  intro s _
  refine ⟨s, ?_⟩
  intro z
  rw [applySubst_id]

/-- Helper: `IsMgu` is symmetric in the two types. -/
theorem isMgu_symm {u : Subst} {t₁ t₂ : UTy} (h : IsMgu u t₁ t₂) : IsMgu u t₂ t₁ := by
  refine ⟨h.1.symm, ?_⟩
  intro s hs
  exact h.2 s hs.symm

/-- **Unification Soundness Theorem**:
    If `unify fuel t₁ t₂` succeeds with `some u`, then `u` unifies `t₁` and `t₂`. -/
theorem unify_sound : ∀ (fuel : Nat) (t₁ t₂ : UTy) (u : Subst),
    unify fuel t₁ t₂ = some u → Unifies u t₁ t₂
  | 0, _, _, _, h => by simp [unify] at h
  | fuel + 1, t₁, t₂, u, h => by
    cases t₁ with
    | tInt =>
      cases t₂ with
      | tInt =>
        simp only [unify, Option.some.injEq] at h
        subst h
        exact rfl
      | tBool => simp [unify] at h
      | tArr _ _ => simp [unify] at h
      | tVar x =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact (singleSubst_unifies x .tInt rfl).symm
    | tBool =>
      cases t₂ with
      | tBool =>
        simp only [unify, Option.some.injEq] at h
        subst h
        exact rfl
      | tInt => simp [unify] at h
      | tArr _ _ => simp [unify] at h
      | tVar x =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact (singleSubst_unifies x .tBool rfl).symm
    | tVar x =>
      cases t₂ with
      | tVar y =>
        simp only [unify] at h
        cases hxy : (x == y) with
        | true =>
          simp only [hxy, ↓reduceIte, Option.some.injEq] at h
          simp only [beq_iff_eq] at hxy
          subst hxy; subst h
          exact rfl
        | false =>
          simp only [hxy, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          have hoc : occurs x (.tVar y) = false := hxy
          exact singleSubst_unifies x (.tVar y) hoc
      | tInt =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact singleSubst_unifies x .tInt rfl
      | tBool =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact singleSubst_unifies x .tBool rfl
      | tArr a b =>
        simp only [unify] at h
        cases hoc : occurs x (.tArr a b) with
        | true => simp [hoc] at h
        | false =>
          simp only [hoc, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          exact singleSubst_unifies x (.tArr a b) hoc
    | tArr a₁ b₁ =>
      cases t₂ with
      | tInt => simp [unify] at h
      | tBool => simp [unify] at h
      | tVar x =>
        simp only [unify] at h
        cases hoc : occurs x (.tArr a₁ b₁) with
        | true => simp [hoc] at h
        | false =>
          simp only [hoc, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          exact (singleSubst_unifies x (.tArr a₁ b₁) hoc).symm
      | tArr a₂ b₂ =>
        simp only [unify] at h
        cases h₁ : unify fuel a₁ a₂ with
        | none => simp [h₁] at h
        | some s₁ =>
          simp only [h₁] at h
          cases h₂ : unify fuel (applySubst s₁ b₁) (applySubst s₁ b₂) with
          | none => simp [h₂] at h
          | some s₂ =>
            simp only [h₂, Option.some.injEq] at h
            subst h
            have ha : Unifies s₁ a₁ a₂ := unify_sound fuel a₁ a₂ s₁ h₁
            have hb : Unifies s₂ (applySubst s₁ b₁) (applySubst s₁ b₂) :=
              unify_sound fuel (applySubst s₁ b₁) (applySubst s₁ b₂) s₂ h₂
            unfold Unifies at ha hb ⊢
            simp only [applySubst, applySubst_comp, ha, hb]

/-- **Most-General Unifier (MGU) Theorem**:
    If `unify fuel t₁ t₂` returns `some u`, then `u` is a Most-General Unifier of `t₁` and `t₂`. -/
theorem unify_mgu : ∀ (fuel : Nat) (t₁ t₂ : UTy) (u : Subst),
    unify fuel t₁ t₂ = some u → IsMgu u t₁ t₂
  | 0, _, _, _, h => by simp [unify] at h
  | fuel + 1, t₁, t₂, u, h => by
    cases t₁ with
    | tInt =>
      cases t₂ with
      | tInt =>
        simp only [unify, Option.some.injEq] at h
        subst h
        exact idSubst_isMgu .tInt
      | tBool => simp [unify] at h
      | tArr _ _ => simp [unify] at h
      | tVar x =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact isMgu_symm (singleSubst_isMgu x .tInt rfl)
    | tBool =>
      cases t₂ with
      | tBool =>
        simp only [unify, Option.some.injEq] at h
        subst h
        exact idSubst_isMgu .tBool
      | tInt => simp [unify] at h
      | tArr _ _ => simp [unify] at h
      | tVar x =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact isMgu_symm (singleSubst_isMgu x .tBool rfl)
    | tVar x =>
      cases t₂ with
      | tVar y =>
        simp only [unify] at h
        cases hxy : (x == y) with
        | true =>
          simp only [hxy, ↓reduceIte, Option.some.injEq] at h
          simp only [beq_iff_eq] at hxy
          subst hxy; subst h
          exact idSubst_isMgu (.tVar x)
        | false =>
          simp only [hxy, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          have hoc : occurs x (.tVar y) = false := hxy
          exact singleSubst_isMgu x (.tVar y) hoc
      | tInt =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact singleSubst_isMgu x .tInt rfl
      | tBool =>
        simp only [unify, occurs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact singleSubst_isMgu x .tBool rfl
      | tArr a b =>
        simp only [unify] at h
        cases hoc : occurs x (.tArr a b) with
        | true => simp [hoc] at h
        | false =>
          simp only [hoc, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          exact singleSubst_isMgu x (.tArr a b) hoc
    | tArr a₁ b₁ =>
      cases t₂ with
      | tInt => simp [unify] at h
      | tBool => simp [unify] at h
      | tVar x =>
        simp only [unify] at h
        cases hoc : occurs x (.tArr a₁ b₁) with
        | true => simp [hoc] at h
        | false =>
          simp only [hoc, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
          subst h
          exact isMgu_symm (singleSubst_isMgu x (.tArr a₁ b₁) hoc)
      | tArr a₂ b₂ =>
        simp only [unify] at h
        cases h₁ : unify fuel a₁ a₂ with
        | none => simp [h₁] at h
        | some s₁ =>
          simp only [h₁] at h
          cases h₂ : unify fuel (applySubst s₁ b₁) (applySubst s₁ b₂) with
          | none => simp [h₂] at h
          | some s₂ =>
            simp only [h₂, Option.some.injEq] at h
            subst h
            have hmgu₁ : IsMgu s₁ a₁ a₂ := unify_mgu fuel a₁ a₂ s₁ h₁
            have hmgu₂ : IsMgu s₂ (applySubst s₁ b₁) (applySubst s₁ b₂) :=
              unify_mgu fuel (applySubst s₁ b₁) (applySubst s₁ b₂) s₂ h₂
            refine ⟨?_, ?_⟩
            · unfold Unifies
              have ha := hmgu₁.1
              have hb := hmgu₂.1
              unfold Unifies at ha hb
              simp only [applySubst, applySubst_comp, ha, hb]
            · intro s hs
              unfold Unifies at hs
              simp only [applySubst, UTy.tArr.injEq] at hs
              obtain ⟨r₁, hr₁⟩ := hmgu₁.2 s hs.1
              have hr₁_all : ∀ t, applySubst s t = applySubst r₁ (applySubst s₁ t) :=
                applySubst_factor_of_var s r₁ s₁ hr₁
              have hr₁_unif_b : Unifies r₁ (applySubst s₁ b₁) (applySubst s₁ b₂) := by
                unfold Unifies
                rw [← hr₁_all b₁, ← hr₁_all b₂, hs.2]
              obtain ⟨r₂, hr₂⟩ := hmgu₂.2 r₁ hr₁_unif_b
              have hr₂_all : ∀ t, applySubst r₁ t = applySubst r₂ (applySubst s₂ t) :=
                applySubst_factor_of_var r₁ r₂ s₂ hr₂
              refine ⟨r₂, ?_⟩
              intro z
              rw [applySubst_comp, hr₁ z, hr₂_all (applySubst s₁ (.tVar z))]

/-- Occurs-check rejection: if `occurs x t = true` and `t ≠ tVar x`, `unify` always returns `none`. -/
theorem unify_occurs_none (fuel : Nat) (x : Nat) (t : UTy)
    (hoc : occurs x t = true) (hne : t ≠ .tVar x) :
    unify fuel (.tVar x) t = none := by
  cases h : unify fuel (.tVar x) t with
  | none => rfl
  | some u =>
    exact absurd (unify_sound fuel (.tVar x) t u h) (occurs_check_unsat x t hoc hne u)

/-- Uniqueness of MGUs up to mutual instantiation (bi-reducibility). -/
theorem mgu_unique_up_to_instantiation {u₁ u₂ : Subst} {t₁ t₂ : UTy}
    (h₁ : IsMgu u₁ t₁ t₂) (h₂ : IsMgu u₂ t₁ t₂) :
    (∃ r₁, ∀ x, applySubst u₂ (.tVar x) = applySubst r₁ (applySubst u₁ (.tVar x))) ∧
    (∃ r₂, ∀ x, applySubst u₁ (.tVar x) = applySubst r₂ (applySubst u₂ (.tVar x))) :=
  ⟨h₁.2 u₂ h₂.1, h₂.2 u₁ h₁.1⟩

-- ============================================================================
-- Section 5: Constraint-List Unification Solver (gift-v1-frontend Constraint Queue)
-- ============================================================================

/-- A substitution `s` satisfies a list of equality constraints `cs`. -/
def UnifiesAll (s : Subst) : List (UTy × UTy) → Prop
  | [] => True
  | (t₁, t₂) :: rest => Unifies s t₁ t₂ ∧ UnifiesAll s rest

/-- `u` is a Most-General Unifier for a list of constraints `cs`. -/
def IsMguAll (u : Subst) (cs : List (UTy × UTy)) : Prop :=
  UnifiesAll u cs ∧
  ∀ s, UnifiesAll s cs → ∃ r, ∀ x, applySubst s (.tVar x) = applySubst r (applySubst u (.tVar x))

theorem unifiesAll_map_comp {s₁ s₂ : Subst} (cs : List (UTy × UTy)) :
    UnifiesAll s₂ (cs.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) ↔
    UnifiesAll (compSubst s₂ s₁) cs := by
  induction cs with
  | nil => simp [UnifiesAll]
  | cons p rest ih =>
    rcases p with ⟨a, b⟩
    simp only [List.map_cons, UnifiesAll, Unifies, applySubst_comp, ih]

/-- Constraint-list unification solver: sequentially solves each equation and propagates the MGU. -/
def unifyConstraints (fuel : Nat) (cs : List (UTy × UTy)) : Option Subst :=
  match cs with
  | [] => some idSubst
  | (t₁, t₂) :: rest =>
    match unify fuel t₁ t₂ with
    | none => none
    | some s₁ =>
      match unifyConstraints fuel (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) with
      | none => none
      | some s₂ => some (compSubst s₂ s₁)
termination_by cs.length

/-- **Constraint-List Soundness Theorem**. -/
theorem unifyConstraints_sound (fuel : Nat) (cs : List (UTy × UTy)) (u : Subst)
    (h : unifyConstraints fuel cs = some u) : UnifiesAll u cs := by
  match cs with
  | [] =>
    simp only [unifyConstraints, Option.some.injEq] at h
    subst h
    trivial
  | (t₁, t₂) :: rest =>
    rw [unifyConstraints] at h
    cases h₁ : unify fuel t₁ t₂ with
    | none => simp [h₁] at h
    | some s₁ =>
      simp only [h₁] at h
      cases h₂ : unifyConstraints fuel (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) with
      | none => simp [h₂] at h
      | some s₂ =>
        simp only [h₂, Option.some.injEq] at h
        subst h
        have hs₁ : Unifies s₁ t₁ t₂ := unify_sound fuel t₁ t₂ s₁ h₁
        have hs₂ : UnifiesAll s₂ (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) :=
          unifyConstraints_sound fuel _ s₂ h₂
        exact ⟨unifies_comp hs₁, (unifiesAll_map_comp rest).mp hs₂⟩
termination_by cs.length

/-- **Constraint-List MGU Theorem**:
    If `unifyConstraints` returns `some u`, then `u` is an MGU of the entire constraint system. -/
theorem unifyConstraints_mgu (fuel : Nat) (cs : List (UTy × UTy)) (u : Subst)
    (h : unifyConstraints fuel cs = some u) : IsMguAll u cs := by
  match cs with
  | [] =>
    simp only [unifyConstraints, Option.some.injEq] at h
    subst h
    refine ⟨trivial, ?_⟩
    intro s _
    exact ⟨s, fun x => by rw [applySubst_id]⟩
  | (t₁, t₂) :: rest =>
    rw [unifyConstraints] at h
    cases h₁ : unify fuel t₁ t₂ with
    | none => simp [h₁] at h
    | some s₁ =>
      simp only [h₁] at h
      cases h₂ : unifyConstraints fuel (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) with
      | none => simp [h₂] at h
      | some s₂ =>
        simp only [h₂, Option.some.injEq] at h
        subst h
        have hmgu₁ : IsMgu s₁ t₁ t₂ := unify_mgu fuel t₁ t₂ s₁ h₁
        have hmgu₂ : IsMguAll s₂ (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) :=
          unifyConstraints_mgu fuel _ s₂ h₂
        refine ⟨⟨unifies_comp hmgu₁.1, (unifiesAll_map_comp rest).mp hmgu₂.1⟩, ?_⟩
        intro s hs
        obtain ⟨r₁, hr₁⟩ := hmgu₁.2 s hs.1
        have hr₁_all : ∀ t, applySubst s t = applySubst r₁ (applySubst s₁ t) :=
          applySubst_factor_of_var s r₁ s₁ hr₁
        have hr₁_rest : UnifiesAll r₁ (rest.map fun p => (applySubst s₁ p.1, applySubst s₁ p.2)) := by
          rw [unifiesAll_map_comp]
          have hlift : ∀ (l : List (UTy × UTy)), UnifiesAll s l → UnifiesAll (compSubst r₁ s₁) l := by
            intro l hl
            induction l with
            | nil => trivial
            | cons p ps ih =>
              rcases p with ⟨a, b⟩
              refine ⟨?_, ih hl.2⟩
              unfold Unifies
              rw [applySubst_comp, applySubst_comp, ← hr₁_all a, ← hr₁_all b]
              exact hl.1
          exact hlift rest hs.2
        obtain ⟨r₂, hr₂⟩ := hmgu₂.2 r₁ hr₁_rest
        have hr₂_all : ∀ t, applySubst r₁ t = applySubst r₂ (applySubst s₂ t) :=
          applySubst_factor_of_var r₁ r₂ s₂ hr₂
        refine ⟨r₂, ?_⟩
        intro z
        rw [applySubst_comp, hr₁ z, hr₂_all (applySubst s₁ (.tVar z))]
termination_by cs.length

-- ============================================================================
-- Section 6: Bidirectional Typing Stability under MGU Substitutions
-- ============================================================================

/-- Core expression language for Gift's bidirectional type checker (`gift-v1-frontend`). -/
inductive Expr where
  | eVar  : Nat → Expr
  | eInt  : Int → Expr
  | eBool : Bool → Expr
  | eLam  : Nat → UTy → Expr → Expr
  | eApp  : Expr → Expr → Expr
  | eAnn  : Expr → UTy → Expr
  deriving DecidableEq, Repr

abbrev TyEnv := Nat → UTy

def extendEnv (Γ : TyEnv) (x : Nat) (τ : UTy) : TyEnv :=
  fun y => if y == x then τ else Γ y

def substEnv (s : Subst) (Γ : TyEnv) : TyEnv :=
  fun y => applySubst s (Γ y)

def substExpr (s : Subst) : Expr → Expr
  | .eVar x      => .eVar x
  | .eInt n      => .eInt n
  | .eBool b     => .eBool b
  | .eLam x τ e  => .eLam x (applySubst s τ) (substExpr s e)
  | .eApp f a    => .eApp (substExpr s f) (substExpr s a)
  | .eAnn e τ    => .eAnn (substExpr s e) (applySubst s τ)

/-- Declarative bidirectional-compatible typing judgment. -/
inductive HasType : TyEnv → Expr → UTy → Prop where
  | tVar  {Γ x} : HasType Γ (.eVar x) (Γ x)
  | tInt  {Γ n} : HasType Γ (.eInt n) .tInt
  | tBool {Γ b} : HasType Γ (.eBool b) .tBool
  | tLam  {Γ x τ₁ τ₂ e} :
      HasType (extendEnv Γ x τ₁) e τ₂ →
      HasType Γ (.eLam x τ₁ e) (.tArr τ₁ τ₂)
  | tApp  {Γ f a τ₁ τ₂} :
      HasType Γ f (.tArr τ₁ τ₂) →
      HasType Γ a τ₁ →
      HasType Γ (.eApp f a) τ₂
  | tAnn  {Γ e τ} :
      HasType Γ e τ →
      HasType Γ (.eAnn e τ) τ

theorem substEnv_extend (s : Subst) (Γ : TyEnv) (x : Nat) (τ : UTy) (y : Nat) :
    substEnv s (extendEnv Γ x τ) y = extendEnv (substEnv s Γ) x (applySubst s τ) y := by
  unfold substEnv extendEnv
  split <;> rfl

/-- **Typing Substitution Stability**:
    Any valid typing derivation remains valid under any type substitution `s`. -/
theorem hasType_subst {Γ : TyEnv} {e : Expr} {τ : UTy} (s : Subst)
    (h : HasType Γ e τ) : HasType (substEnv s Γ) (substExpr s e) (applySubst s τ) := by
  induction h with
  | tVar => exact .tVar
  | tInt => exact .tInt
  | tBool => exact .tBool
  | @tLam Γ x τ₁ τ₂ e _ ih =>
    have heq : substEnv s (extendEnv Γ x τ₁) = extendEnv (substEnv s Γ) x (applySubst s τ₁) :=
      funext (substEnv_extend s Γ x τ₁)
    rw [heq] at ih
    exact .tLam ih
  | tApp _ _ ihf iha => exact .tApp ihf iha
  | tAnn _ ih => exact .tAnn ih

/-- **Bidirectional Application Unification Soundness**:
    If `f` has inferred type `τf`, `a` has inferred type `τa`, and `unify fuel τf (τa → τr) = some u`,
    then under the MGU `u`, `eApp f a` has type `applySubst u τr`. -/
theorem bidir_app_unify_sound {Γ : TyEnv} {f a : Expr} {τf τa τr : UTy}
    {fuel : Nat} {u : Subst}
    (hf : HasType Γ f τf)
    (ha : HasType Γ a τa)
    (hunif : unify fuel τf (.tArr τa τr) = some u) :
    HasType (substEnv u Γ) (substExpr u (.eApp f a)) (applySubst u τr) := by
  have hsound : applySubst u τf = .tArr (applySubst u τa) (applySubst u τr) :=
    unify_sound fuel τf (.tArr τa τr) u hunif
  have hf' := hasType_subst u hf
  rw [hsound] at hf'
  have ha' := hasType_subst u ha
  exact .tApp hf' ha'

-- ============================================================================
-- Section 7: Concrete Machine-Checked Examples
-- ============================================================================

/-- Example 1: Unifying `(α₀ → Int)` with `(Bool → α₁)` yields `α₀ ↦ Bool, α₁ ↦ Int`. -/
example :
    ∃ u, unify 10 (.tArr (.tVar 0) .tInt) (.tArr .tBool (.tVar 1)) = some u ∧
         u 0 = .tBool ∧ u 1 = .tInt := by
  refine ⟨compSubst (singleSubst 1 .tInt) (singleSubst 0 .tBool), rfl, rfl, rfl⟩

/-- Example 2: Occurs check rejects cyclic equation `α₀ = α₀ → Int`. -/
example : unify 10 (.tVar 0) (.tArr (.tVar 0) .tInt) = none := rfl

/-- Example 3: Structural mismatch `Int = Bool` is rejected. -/
example : unify 10 .tInt .tBool = none := rfl

-- ============================================================================
-- Section 8: Axiom Verification Audit
-- ============================================================================

#print axioms applySubst_id
#print axioms applySubst_comp
#print axioms occurs_check_unsat
#print axioms occurs_check_unsat_symm
#print axioms unify_sound
#print axioms unify_mgu
#print axioms unify_occurs_none
#print axioms mgu_unique_up_to_instantiation
#print axioms unifyConstraints_sound
#print axioms unifyConstraints_mgu
#print axioms hasType_subst
#print axioms bidir_app_unify_sound

end Gift32
