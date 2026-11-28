-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2)
-- @spec(SPEC-M3)
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(TypeAndEffectSoundness)

namespace Gift52_ParadigmSeamAndControlClosure

/-! ## 1. `check cond else { e : Never }` & Statement `when` Soundness (`G-09`) -/

inductive CtrlTy where
  | neverTy
  | unitTy
  | valTy
  deriving DecidableEq, Repr

def validFlatGuardElse (t : CtrlTy) : Bool :=
  t == .neverTy

def validWhenWithoutElse (t : CtrlTy) : Bool :=
  t == .unitTy || t == .neverTy

inductive CtrlBlock where
  | flatGuard (elseTy : CtrlTy)
  | whenNoElse (bodyTy : CtrlTy)
  | seq (first second : CtrlBlock)
  deriving DecidableEq, Repr

def ctrlBlockValid : CtrlBlock → Bool
  | .flatGuard t  => validFlatGuardElse t
  | .whenNoElse t => validWhenWithoutElse t
  | .seq b₁ b₂    => ctrlBlockValid b₁ && ctrlBlockValid b₂

def ctrlBlockGuardsNever : CtrlBlock → Prop
  | .flatGuard t  => t = .neverTy
  | .whenNoElse _ => True
  | .seq b₁ b₂    => ctrlBlockGuardsNever b₁ ∧ ctrlBlockGuardsNever b₂

def ctrlBlockNoValWhen : CtrlBlock → Prop
  | .flatGuard _  => True
  | .whenNoElse t => t ≠ .valTy
  | .seq b₁ b₂    => ctrlBlockNoValWhen b₁ ∧ ctrlBlockNoValWhen b₂

theorem flat_guard_iff_never_and_valid_when (t : CtrlTy) :
    (validFlatGuardElse t = true ↔ t = .neverTy) ∧
    (validFlatGuardElse t = true → validWhenWithoutElse t = true) := by
  cases t with
  | neverTy =>
    simp [validFlatGuardElse, validWhenWithoutElse]
  | unitTy =>
    simp [validFlatGuardElse, validWhenWithoutElse]
  | valTy =>
    simp [validFlatGuardElse, validWhenWithoutElse]

theorem when_without_else_characterization (t : CtrlTy) :
    validWhenWithoutElse t = true ↔ (t = .unitTy ∨ t = .neverTy) ∧ t ≠ .valTy := by
  cases t with
  | neverTy =>
    simp [validWhenWithoutElse]
  | unitTy =>
    simp [validWhenWithoutElse]
  | valTy =>
    simp [validWhenWithoutElse]

theorem ctrlBlock_valid_sound (b : CtrlBlock) :
    ctrlBlockValid b = true ↔ ctrlBlockGuardsNever b ∧ ctrlBlockNoValWhen b := by
  induction b with
  | flatGuard t =>
    cases t <;> simp [ctrlBlockValid, ctrlBlockGuardsNever, ctrlBlockNoValWhen, validFlatGuardElse]
  | whenNoElse t =>
    cases t <;> simp [ctrlBlockValid, ctrlBlockGuardsNever, ctrlBlockNoValWhen, validWhenWithoutElse]
  | seq b₁ b₂ ih₁ ih₂ =>
    simp only [ctrlBlockValid, Bool.and_eq_true, ctrlBlockGuardsNever, ctrlBlockNoValWhen, ih₁, ih₂]
    constructor
    · rintro ⟨⟨hg₁, hw₁⟩, ⟨hg₂, hw₂⟩⟩
      exact ⟨⟨hg₁, hg₂⟩, ⟨hw₁, hw₂⟩⟩
    · rintro ⟨⟨hg₁, hg₂⟩, ⟨hw₁, hw₂⟩⟩
      exact ⟨⟨hg₁, hw₁⟩, ⟨hg₂, hw₂⟩⟩

/-! ## 2. Scoped `port` Closure Non-Escape & Cross-Suspend `StaleView` (`G-10`) -/

structure ClosureCap where
  capturesScopedPort : Bool
  escapesScope : Bool
  deriving DecidableEq, Repr

def closureSafe (c : ClosureCap) : Bool :=
  !(c.capturesScopedPort && c.escapesScope)

def allClosuresSafe : List ClosureCap → Bool
  | []      => true
  | c :: cs => closureSafe c && allClosuresSafe cs

theorem scoped_port_closure_cannot_escape (c : ClosureCap)
    (h_cap : c.capturesScopedPort = true) (h_safe : closureSafe c = true) :
    c.escapesScope = false := by
  cases he : c.escapesScope
  · rfl
  · simp [closureSafe, h_cap, he] at h_safe

theorem allClosuresSafe_forbids_scoped_escape (cs : List ClosureCap)
    (h_all : allClosuresSafe cs = true) :
    ∀ c ∈ cs, c.capturesScopedPort = true → c.escapesScope = false := by
  induction cs with
  | nil =>
    intro c hc
    cases hc
  | cons x xs ih =>
    simp only [allClosuresSafe, Bool.and_eq_true] at h_all
    intro c hc h_cap
    simp only [List.mem_cons] at hc
    cases hc with
    | inl hEq =>
      subst hEq
      exact scoped_port_closure_cannot_escape c h_cap h_all.1
    | inr hMem =>
      exact ih h_all.2 c hMem h_cap

structure EntityBinding where
  crossedSuspend : Bool
  attemptsMutate : Bool
  deriving DecidableEq, Repr

def staleViewSafe (b : EntityBinding) : Bool :=
  !(b.crossedSuspend && b.attemptsMutate)

def allBindingsSafe : List EntityBinding → Bool
  | []      => true
  | b :: bs => staleViewSafe b && allBindingsSafe bs

theorem suspended_binding_forbids_mutation (b : EntityBinding)
    (h_sus : b.crossedSuspend = true) (h_safe : staleViewSafe b = true) :
    b.attemptsMutate = false := by
  cases hm : b.attemptsMutate
  · rfl
  · simp [staleViewSafe, h_sus, hm] at h_safe

theorem allBindingsSafe_forbids_suspended_mutation (bs : List EntityBinding)
    (h_all : allBindingsSafe bs = true) :
    ∀ b ∈ bs, b.crossedSuspend = true → b.attemptsMutate = false := by
  induction bs with
  | nil =>
    intro b hb
    cases hb
  | cons x xs ih =>
    simp only [allBindingsSafe, Bool.and_eq_true] at h_all
    intro b hb h_sus
    simp only [List.mem_cons] at hb
    cases hb with
    | inl hEq =>
      subst hEq
      exact suspended_binding_forbids_mutation b h_sus h_all.1
    | inr hMem =>
      exact ih h_all.2 b hMem h_sus

/-! ## 3. String Interpolation Taint Homomorphism (`G-11`) -/

inductive Taint where
  | clean
  | untrusted
  | secret
  deriving DecidableEq, Repr

def interpJoin : Taint → Taint → Option Taint
  | .secret, _        => none
  | _, .secret        => none
  | .untrusted, _     => some .untrusted
  | _, .untrusted     => some .untrusted
  | .clean, .clean    => some .clean

def interpFold : List Taint → Option Taint
  | [] => some .clean
  | t :: ts =>
    match interpFold ts with
    | none => none
    | some acc => interpJoin t acc

theorem interpJoin_secret_absorbs_and_comm (a b : Taint) :
    interpJoin a b = interpJoin b a ∧
    (a = .secret ∨ b = .secret → interpJoin a b = none) := by
  cases a with
  | clean =>
    cases b <;> simp [interpJoin]
  | untrusted =>
    cases b <;> simp [interpJoin]
  | secret =>
    cases b <;> simp [interpJoin]

theorem untrusted_monotone_in_interp (t : Taint) (h : t ≠ .secret) :
    interpJoin .untrusted t = some .untrusted := by
  cases t with
  | clean => rfl
  | untrusted => rfl
  | secret => contradiction

theorem interpJoin_never_some_secret (a b : Taint) :
    interpJoin a b ≠ some .secret := by
  cases a with
  | clean => cases b <;> simp [interpJoin]
  | untrusted => cases b <;> simp [interpJoin]
  | secret => cases b <;> simp [interpJoin]

theorem interpFold_never_some_secret (ts : List Taint) :
    interpFold ts ≠ some .secret := by
  induction ts with
  | nil =>
    simp [interpFold]
  | cons t rest ih =>
    simp only [interpFold]
    cases hrest : interpFold rest with
    | none =>
      simp
    | some acc =>
      exact interpJoin_never_some_secret t acc

theorem interpFold_none_iff_secret_mem (ts : List Taint) :
    interpFold ts = none ↔ .secret ∈ ts := by
  induction ts with
  | nil =>
    simp [interpFold]
  | cons t rest ih =>
    simp only [interpFold, List.mem_cons]
    cases hrest : interpFold rest with
    | none =>
      have hmem : .secret ∈ rest := ih.mp hrest
      simp [hmem]
    | some acc =>
      have hnot : .secret ∉ rest := by
        intro hmem
        have hnone := ih.mpr hmem
        rw [hrest] at hnone
        cases hnone
      cases acc with
      | secret =>
        exact False.elim (interpFold_never_some_secret rest hrest)
      | clean =>
        cases t <;> simp [interpJoin, hnot]
      | untrusted =>
        cases t <;> simp [interpJoin, hnot]

theorem interpFold_some_clean_iff_all_clean (ts : List Taint) :
    interpFold ts = some .clean ↔ ∀ t ∈ ts, t = .clean := by
  induction ts with
  | nil =>
    simp [interpFold]
  | cons t rest ih =>
    simp only [interpFold, List.mem_cons]
    cases hrest : interpFold rest with
    | none =>
      constructor
      · intro h
        cases h
      · intro hall
        have hsec : .secret ∈ rest := (interpFold_none_iff_secret_mem rest).mp hrest
        have hEq := hall .secret (Or.inr hsec)
        cases hEq
    | some acc =>
      cases acc with
      | secret =>
        exact False.elim (interpFold_never_some_secret rest hrest)
      | untrusted =>
        constructor
        · intro h
          cases t <;> simp [interpJoin] at h
        · intro hall
          have hclean : interpFold rest = some .clean :=
            ih.mpr (fun x hx => hall x (Or.inr hx))
          rw [hrest] at hclean
          cases hclean
      | clean =>
        have hrest_clean : ∀ x ∈ rest, x = .clean := ih.mp hrest
        cases t with
        | clean =>
          simp only [interpJoin]
          constructor
          · intro _ x hx
            cases hx with
            | inl h => exact h
            | inr h => exact hrest_clean x h
          · intro _
            trivial
        | untrusted =>
          simp only [interpJoin]
          constructor
          · intro h
            cases h
          · intro hall
            have h := hall .untrusted (Or.inl rfl)
            cases h
        | secret =>
          simp only [interpJoin]
          constructor
          · intro h
            cases h
          · intro hall
            have h := hall .secret (Or.inl rfl)
            cases h

/-! ## 4. Bounded Semilattice Join Properties & List-Fold Monotonicity -/

inductive Zone where
  | zA | zB | zC
  deriving DecidableEq, Repr

def zoneJoin : Zone → Zone → Zone
  | .zC, _   => .zC
  | _, .zC   => .zC
  | .zB, _   => .zB
  | _, .zB   => .zB
  | .zA, .zA => .zA

def zoneRank : Zone → Nat
  | .zA => 0
  | .zB => 1
  | .zC => 2

def zoneLe (a b : Zone) : Prop :=
  zoneRank a ≤ zoneRank b

def zoneFold : List Zone → Zone
  | []      => .zA
  | z :: zs => zoneJoin z (zoneFold zs)

theorem zoneJoin_semilattice_laws (a b c : Zone) :
    zoneJoin a b = zoneJoin b a ∧
    zoneJoin (zoneJoin a b) c = zoneJoin a (zoneJoin b c) ∧
    zoneJoin a a = a ∧
    zoneJoin .zA a = a ∧
    zoneJoin .zC a = .zC := by
  constructor
  · cases a <;> cases b <;> rfl
  · constructor
    · cases a <;> cases b <;> cases c <;> rfl
    · constructor
      · cases a <;> rfl
      · constructor
        · cases a <;> rfl
        · cases a <;> rfl

theorem zoneJoin_is_lub (a b u : Zone) :
    zoneLe a (zoneJoin a b) ∧
    zoneLe b (zoneJoin a b) ∧
    (zoneLe a u → zoneLe b u → zoneLe (zoneJoin a b) u) := by
  constructor
  · cases a <;> cases b <;> simp [zoneLe, zoneJoin, zoneRank]
  · constructor
    · cases a <;> cases b <;> simp [zoneLe, zoneJoin, zoneRank]
    · intro ha hb
      cases a <;> cases b <;> cases u <;> simp [zoneLe, zoneJoin, zoneRank] at ha hb ⊢

theorem zoneFold_upper_bound (zs : List Zone) :
    ∀ z ∈ zs, zoneLe z (zoneFold zs) := by
  induction zs with
  | nil =>
    intro z hz
    cases hz
  | cons x xs ih =>
    intro z hz
    simp only [zoneFold, List.mem_cons] at hz ⊢
    cases hz with
    | inl hEq =>
      subst hEq
      exact (zoneJoin_is_lub z (zoneFold xs) .zC).1
    | inr hMem =>
      have h1 : zoneLe z (zoneFold xs) := ih z hMem
      have h2 : zoneLe (zoneFold xs) (zoneJoin x (zoneFold xs)) :=
        (zoneJoin_is_lub x (zoneFold xs) .zC).2.1
      exact Nat.le_trans h1 h2

theorem zoneFold_append_homomorphism (xs ys : List Zone) :
    zoneFold (xs ++ ys) = zoneJoin (zoneFold xs) (zoneFold ys) := by
  induction xs with
  | nil =>
    simp only [List.nil_append, zoneFold]
    exact ((zoneJoin_semilattice_laws (zoneFold ys) .zA .zA).2.2.2.1).symm
  | cons x rest ih =>
    simp only [List.cons_append, zoneFold, ih]
    exact ((zoneJoin_semilattice_laws x (zoneFold rest) (zoneFold ys)).2.1).symm

end Gift52_ParadigmSeamAndControlClosure
