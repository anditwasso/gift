-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(MemoryAndResourceSafety)
/-! Gift39: Separation Logic (`∗`, `-∗`, `l ↦ v`) & Soundness of the Reynolds/O'Hearn Frame Rule. -/

namespace Gift39

/-! ## 1. Partial Heaps & Disjoint Union Algebra -/

abbrev Heap := Nat → Option Int
def hEmpty : Heap := fun _ => none
def hSingle (l : Nat) (v : Int) : Heap := fun l' => if l' = l then some v else none
def hUpdate (h : Heap) (l : Nat) (ov : Option Int) : Heap := fun l' => if l' = l then ov else h l'
def Disjoint (h₁ h₂ : Heap) : Prop := ∀ l, h₁ l = none ∨ h₂ l = none

def hUnion (h₁ h₂ : Heap) : Heap :=
  fun l =>
    match h₁ l with
    | some v => some v
    | none => h₂ l

theorem disjoint_symm {h₁ h₂ : Heap} (hd : Disjoint h₁ h₂) : Disjoint h₂ h₁ :=
  fun l =>
    match hd l with
    | .inl h => .inr h
    | .inr h => .inl h

theorem disjoint_empty_left (h : Heap) : Disjoint hEmpty h := fun _ => .inl rfl
theorem hUnion_empty_left (h : Heap) : hUnion hEmpty h = h := funext fun _ => rfl

theorem hUnion_comm {h₁ h₂ : Heap} (hd : Disjoint h₁ h₂) : hUnion h₁ h₂ = hUnion h₂ h₁ := by
  funext l
  simp only [hUnion]
  cases hd l with
  | inl h =>
    rw [h]
    cases h₂ l <;> rfl
  | inr h =>
    rw [h]
    cases h₁ l <;> rfl

theorem hUnion_assoc (h₁ h₂ h₃ : Heap) : hUnion (hUnion h₁ h₂) h₃ = hUnion h₁ (hUnion h₂ h₃) := by
  funext l
  simp only [hUnion]
  cases h₁ l <;> rfl

theorem disjoint_union_left {h₁ h₂ h₃ : Heap}
    (h12 : Disjoint h₁ h₂) (h13 : Disjoint h₁ h₃) : Disjoint h₁ (hUnion h₂ h₃) := by
  intro l
  cases h12 l with
  | inl h1 => exact .inl h1
  | inr h2 =>
    cases h13 l with
    | inl h1 => exact .inl h1
    | inr h3 => exact .inr (by simp only [hUnion, h2, h3])

theorem disjoint_union_right {h₁ h₂ h₃ : Heap}
    (h13 : Disjoint h₁ h₃) (h23 : Disjoint h₂ h₃) : Disjoint (hUnion h₁ h₂) h₃ :=
  disjoint_symm (disjoint_union_left (disjoint_symm h13) (disjoint_symm h23))

theorem disjoint_of_union_left {h₁ h₂ h₃ : Heap}
    (hd : Disjoint (hUnion h₁ h₂) h₃) : Disjoint h₁ h₃ := by
  intro l
  cases hd l with
  | inl hu =>
    simp only [hUnion] at hu
    cases h1 : h₁ l with
    | none => exact .inl rfl
    | some _ =>
      rw [h1] at hu
      cases hu
  | inr h3 => exact .inr h3

theorem disjoint_of_union_right {h₁ h₂ h₃ : Heap}
    (hd : Disjoint (hUnion h₁ h₂) h₃) : Disjoint h₂ h₃ := by
  intro l
  cases hd l with
  | inl hu =>
    simp only [hUnion] at hu
    cases h1 : h₁ l with
    | none =>
      rw [h1] at hu
      exact .inl hu
    | some _ =>
      rw [h1] at hu
      cases hu
  | inr h3 => exact .inr h3

theorem disjoint_some_none {h₁ h₂ : Heap} {l : Nat} {v : Int}
    (hd : Disjoint h₁ h₂) (h1 : h₁ l = some v) : h₂ l = none := by
  cases hd l with
  | inl hn =>
    rw [h1] at hn
    cases hn
  | inr h2 => exact h2

theorem hUpdate_single (l : Nat) (v v' : Int) :
    hUpdate (hSingle l v) l (some v') = hSingle l v' := by
  funext l'
  simp only [hUpdate, hSingle]
  split <;> rfl

theorem hUpdate_single_none (l : Nat) (v : Int) : hUpdate (hSingle l v) l none = hEmpty := by
  funext l'
  simp only [hUpdate, hSingle, hEmpty]
  split <;> rfl

theorem hUpdate_empty_some (l : Nat) (v : Int) : hUpdate hEmpty l (some v) = hSingle l v := by
  funext l'
  simp only [hUpdate, hEmpty, hSingle]

theorem hUpdate_union_left {h₁ h₂ : Heap} {l : Nat} (ov : Option Int) (h2none : h₂ l = none) :
    hUpdate (hUnion h₁ h₂) l ov = hUnion (hUpdate h₁ l ov) h₂ := by
  funext l'
  simp only [hUpdate, hUnion]
  by_cases hEq : l' = l
  · subst hEq
    simp only [↓reduceIte]
    cases ov with
    | none => exact h2none.symm
    | some _ => rfl
  · simp only [hEq, ↓reduceIte]

theorem disjoint_update_left {h₁ h₂ : Heap} {l : Nat} (ov : Option Int)
    (hd : Disjoint h₁ h₂) (h2none : h₂ l = none) : Disjoint (hUpdate h₁ l ov) h₂ := by
  intro l'
  by_cases hEq : l' = l
  · subst hEq
    exact .inr h2none
  · simp only [hUpdate, hEq, ↓reduceIte]
    exact hd l'

/-! ## 2. Separation Logic Assertions & Monoid / Wand Laws -/

abbrev HProp := Heap → Prop
def emp : HProp := fun h => h = hEmpty
def ptsTo (l : Nat) (v : Int) : HProp := fun h => h = hSingle l v
def sepConj (P Q : HProp) : HProp :=
  fun h => ∃ h₁ h₂, Disjoint h₁ h₂ ∧ h = hUnion h₁ h₂ ∧ P h₁ ∧ Q h₂
def wand (P Q : HProp) : HProp := fun h => ∀ h₁, Disjoint h h₁ → P h₁ → Q (hUnion h h₁)
def pure (p : Prop) : HProp := fun h => p ∧ h = hEmpty
def entails (P Q : HProp) : Prop := ∀ h, P h → Q h

scoped infixr:35 " ∗ " => sepConj
scoped infixr:30 " -∗ " => wand
scoped infix:25 " ⊢ " => entails
scoped notation:40 l " ↦ " v => ptsTo l v

theorem entails_refl (P : HProp) : P ⊢ P := fun _ hp => hp

theorem sepConj_comm (P Q : HProp) : (P ∗ Q) = (Q ∗ P) := by
  funext h
  apply propext
  constructor
  · rintro ⟨h₁, h₂, hd, hu, hp, hq⟩
    exact ⟨h₂, h₁, disjoint_symm hd, by rw [hu, hUnion_comm hd], hq, hp⟩
  · rintro ⟨h₁, h₂, hd, hu, hq, hp⟩
    exact ⟨h₂, h₁, disjoint_symm hd, by rw [hu, hUnion_comm hd], hp, hq⟩

theorem sepConj_assoc (P Q R : HProp) : ((P ∗ Q) ∗ R) = (P ∗ (Q ∗ R)) := by
  funext h
  apply propext
  constructor
  · rintro ⟨_, h₃, hd12_3, hu1, ⟨h₁, h₂, hd12, rfl, hp, hq⟩, hr⟩
    exact ⟨h₁, hUnion h₂ h₃, disjoint_union_left hd12 (disjoint_of_union_left hd12_3),
      by rw [hu1, hUnion_assoc], hp, ⟨h₂, h₃, disjoint_of_union_right hd12_3, rfl, hq, hr⟩⟩
  · rintro ⟨h₁, _, hd1_23, hu1, hp, ⟨h₂, h₃, hd23, rfl, hq, hr⟩⟩
    exact ⟨hUnion h₁ h₂, h₃,
      disjoint_union_right (disjoint_symm (disjoint_of_union_right (disjoint_symm hd1_23))) hd23,
      by rw [hu1, hUnion_assoc],
      ⟨h₁, h₂, disjoint_symm (disjoint_of_union_left (disjoint_symm hd1_23)), rfl, hp, hq⟩, hr⟩

theorem sepConj_emp_left (P : HProp) : (emp ∗ P) = P := by
  funext h
  apply propext
  constructor
  · rintro ⟨_, h₂, _, hu, hemp, hp⟩
    rw [emp] at hemp
    subst hemp
    rw [hu, hUnion_empty_left]
    exact hp
  · exact fun hp => ⟨hEmpty, h, disjoint_empty_left h, (hUnion_empty_left h).symm, rfl, hp⟩

theorem sepConj_emp_right (P : HProp) : (P ∗ emp) = P := by
  rw [sepConj_comm, sepConj_emp_left]

/-- Magic Wand adjunction: `(P ∗ Q) ⊢ R ↔ P ⊢ (Q -∗ R)`. -/
theorem wand_adjunction (P Q R : HProp) : ((P ∗ Q) ⊢ R) ↔ (P ⊢ (Q -∗ R)) :=
  ⟨fun hPQR h₁ hp h₂ hd hq => hPQR (hUnion h₁ h₂) ⟨h₁, h₂, hd, rfl, hp, hq⟩,
   fun hP_QR _ ⟨h₁, h₂, hd, hu, hp, hq⟩ => hu ▸ hP_QR h₁ hp h₂ hd hq⟩

/-- Magic Wand modus ponens: `(P -∗ Q) ∗ P ⊢ Q`. -/
theorem wand_modus_ponens (P Q : HProp) : ((P -∗ Q) ∗ P) ⊢ Q :=
  (wand_adjunction (P -∗ Q) P Q).mpr (entails_refl (P -∗ Q))

/-- Exclusive ownership: no heap simultaneously satisfies `l ↦ v₁ ∗ l ↦ v₂`. -/
theorem ptsTo_disjoint (l : Nat) (v₁ v₂ : Int) (h : Heap) : ((l ↦ v₁) ∗ (l ↦ v₂)) h → False := by
  rintro ⟨_, _, hd, _, hp1, hp2⟩
  rw [ptsTo] at hp1 hp2
  subst hp1
  subst hp2
  cases hd l with
  | inl h1 => simp [hSingle] at h1
  | inr h2 => simp [hSingle] at h2

/-! ## 3. Heap Commands, Locality & Non-Locality of Fixed-Address Alloc -/

inductive HCmd where
  | skip  : HCmd
  | seq   : HCmd → HCmd → HCmd
  | write : Nat → Int → HCmd
  | alloc : Nat → Int → HCmd
  | free  : Nat → HCmd
  deriving Repr

def HStep : HCmd → Heap → Option Heap
  | .skip, h => some h
  | .seq c₁ c₂, h =>
    match HStep c₁ h with
    | some h' => HStep c₂ h'
    | none => none
  | .write l v, h =>
    match h l with
    | some _ => some (hUpdate h l (some v))
    | none => none
  | .alloc l v, h =>
    match h l with
    | none => some (hUpdate h l (some v))
    | some _ => none
  | .free l, h =>
    match h l with
    | some _ => some (hUpdate h l none)
    | none => none

def IsLocal (c : HCmd) : Prop :=
  ∀ h₁ h₂ h₁', Disjoint h₁ h₂ → HStep c h₁ = some h₁' →
    Disjoint h₁' h₂ ∧ HStep c (hUnion h₁ h₂) = some (hUnion h₁' h₂)

theorem isLocal_skip : IsLocal .skip := by
  intro _ _ _ hd hstep
  simp only [HStep, Option.some.injEq] at hstep
  subst hstep
  exact ⟨hd, rfl⟩

theorem isLocal_write (l : Nat) (v : Int) : IsLocal (.write l v) := by
  intro h₁ h₂ h₁' hd hstep
  simp only [HStep] at hstep
  cases h1l : h₁ l with
  | none =>
    rw [h1l] at hstep
    cases hstep
  | some _ =>
    rw [h1l] at hstep
    simp only [Option.some.injEq] at hstep
    subst hstep
    have h2l := disjoint_some_none hd h1l
    exact ⟨disjoint_update_left (some v) hd h2l,
      by
        simp only [HStep, hUnion, h1l]
        rw [hUpdate_union_left (some v) h2l]⟩

theorem isLocal_free (l : Nat) : IsLocal (.free l) := by
  intro h₁ h₂ h₁' hd hstep
  simp only [HStep] at hstep
  cases h1l : h₁ l with
  | none =>
    rw [h1l] at hstep
    cases hstep
  | some _ =>
    rw [h1l] at hstep
    simp only [Option.some.injEq] at hstep
    subst hstep
    have h2l := disjoint_some_none hd h1l
    exact ⟨disjoint_update_left none hd h2l,
      by
        simp only [HStep, hUnion, h1l]
        rw [hUpdate_union_left none h2l]⟩

theorem isLocal_seq {c₁ c₂ : HCmd} (hloc₁ : IsLocal c₁) (hloc₂ : IsLocal c₂) :
    IsLocal (.seq c₁ c₂) := by
  intro h₁ h₂ h₁' hd hstep
  simp only [HStep] at hstep
  cases h1 : HStep c₁ h₁ with
  | none =>
    rw [h1] at hstep
    cases hstep
  | some hm =>
    rw [h1] at hstep
    have ⟨hdm, hstep1⟩ := hloc₁ h₁ h₂ hm hd h1
    have ⟨hd', hstep2⟩ := hloc₂ hm h₂ h₁' hdm hstep
    exact ⟨hd', by simp only [HStep, hstep1, hstep2]⟩

/-- Fixed-address `alloc l v` is not unconditionally local. -/
theorem alloc_not_local (l : Nat) (v : Int) : ¬ IsLocal (.alloc l v) := by
  intro hloc
  have ⟨hd', _⟩ := hloc hEmpty (hSingle l 0) (hSingle l v) (disjoint_empty_left _)
    (by simp only [HStep, hEmpty, hUpdate_empty_some])
  cases hd' l with
  | inl h1 => simp [hSingle] at h1
  | inr h2 => simp [hSingle] at h2

/-! ## 4. Hoare Triples & Soundness of the Frame Rule -/

def Triple (P : HProp) (c : HCmd) (Q : HProp) : Prop :=
  ∀ h, P h → ∃ h', HStep c h = some h' ∧ Q h'

/-- Reynolds/O'Hearn Frame Rule Soundness. -/
theorem frame_rule_sound (c : HCmd) (P Q R : HProp) (hloc : IsLocal c) (ht : Triple P c Q) :
    Triple (P ∗ R) c (Q ∗ R) := by
  intro _ ⟨h₁, h₂, hd, hu, hp, hr⟩
  obtain ⟨h₁', hstep1, hq⟩ := ht h₁ hp
  obtain ⟨hd', hstep12⟩ := hloc h₁ h₂ h₁' hd hstep1
  exact ⟨hUnion h₁' h₂, hu ▸ hstep12, ⟨h₁', h₂, hd', rfl, hq, hr⟩⟩

theorem write_rule_sound (l : Nat) (v v' : Int) :
    Triple (ptsTo l v) (.write l v') (ptsTo l v') := by
  intro h hp
  rw [ptsTo] at hp
  subst hp
  exact ⟨hSingle l v', by simp only [HStep, hSingle, ↓reduceIte]; rw [hUpdate_single], rfl⟩

theorem free_rule_sound (l : Nat) (v : Int) : Triple (ptsTo l v) (.free l) emp := by
  intro h hp
  rw [ptsTo] at hp
  subst hp
  exact ⟨hEmpty, by simp only [HStep, hSingle, ↓reduceIte]; rw [hUpdate_single_none], rfl⟩

theorem alloc_rule_sound (l : Nat) (v : Int) : Triple emp (.alloc l v) (ptsTo l v) := by
  intro h hp
  rw [emp] at hp
  subst hp
  exact ⟨hSingle l v, by simp only [HStep, hEmpty]; rw [hUpdate_empty_some], rfl⟩

theorem alloc_frame_fresh_sound (l : Nat) (v : Int) (R : HProp) (hfresh : ∀ h, R h → h l = none) :
    Triple (emp ∗ R) (.alloc l v) ((ptsTo l v) ∗ R) := by
  intro _ ⟨_, h₂, _, hu, hemp, hr⟩
  rw [emp] at hemp
  subst hemp
  have h2l := hfresh h₂ hr
  have hd' : Disjoint (hSingle l v) h₂ := fun l' => by
    by_cases hEq : l' = l
    · subst hEq
      exact .inr h2l
    · exact .inl (by simp [hSingle, hEq])
  refine ⟨hUnion (hSingle l v) h₂, ?_, ⟨hSingle l v, h₂, hd', rfl, rfl, hr⟩⟩
  rw [hu, hUnion_empty_left]
  simp only [HStep, h2l]
  congr 1
  funext l'
  simp only [hUpdate, hUnion, hSingle]
  split <;> rfl

theorem skip_rule_sound (P : HProp) : Triple P .skip P := fun h hp => ⟨h, rfl, hp⟩

theorem seq_rule_sound {P Q R : HProp} {c₁ c₂ : HCmd}
    (ht₁ : Triple P c₁ Q) (ht₂ : Triple Q c₂ R) : Triple P (.seq c₁ c₂) R := by
  intro h hp
  obtain ⟨h₁, hstep1, hq⟩ := ht₁ h hp
  obtain ⟨h₂, hstep2, hr⟩ := ht₂ h₁ hq
  exact ⟨h₂, by simp only [HStep, hstep1, hstep2], hr⟩

theorem conseq_rule_sound {P P' Q Q' : HProp} {c : HCmd}
    (hP : P ⊢ P') (ht : Triple P' c Q') (hQ : Q' ⊢ Q) : Triple P c Q := by
  intro h hp
  obtain ⟨h', hstep, hq'⟩ := ht h (hP h hp)
  exact ⟨h', hstep, hQ h' hq'⟩

end Gift39
