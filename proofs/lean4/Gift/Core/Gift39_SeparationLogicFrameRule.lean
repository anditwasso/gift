-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(MemoryAndResourceSafety)
/-!
# Gift39: Separation Logic (`*`, `-*`, `l ↦ v`) & Soundness of the Frame Rule

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib) of:
1. Partial heaps (`Heap := Nat → Option Int`), disjointness, empty heap, singleton
   heaps, heap updates, and disjoint union algebra.
2. Separation logic assertion language (`HProp := Heap → Prop`):
   `emp`, `ptsTo` (`l ↦ v`), `sepConj` (`*`), `wand` (`-*`), `pure`, and entailment (`⊢`).
3. Commutative monoid laws for `*` with `emp`, the Magic Wand residuation/adjunction
   `(P * Q) ⊢ R ↔ P ⊢ (Q -* R)`, and exclusive ownership (`ptsTo_disjoint`).
4. Local-action operational semantics `HStep : HCmd → Heap → Option Heap` for
   `HCmd` (`skip`, `seq`, `write`, `alloc`, `free`) and the Locality / Frame Property
   (`IsLocal`), including proofs of locality for `skip`, `write`, `free`, `seq`
   and the classic non-locality counterexample for deterministic fixed-address `alloc`.
5. Separation logic Hoare triples (`Triple P c Q`) and soundness of the
   Reynolds/O'Hearn Frame Rule (`frame_rule_sound`), plus `write_rule_sound`,
   `free_rule_sound`, `alloc_rule_sound`, `skip_rule_sound`, `seq_rule_sound`,
   and `conseq_rule_sound`.

Foundation for MVS-2A exclusive mutable ownership in Gift.
-/

namespace Gift39

/-! ## 1. Partial Heaps and Disjoint Union Algebra -/

/-- A partial heap maps memory addresses (`Nat`) to optional integer values. -/
abbrev Heap := Nat → Option Int

/-- The empty heap has no allocated addresses. -/
def hEmpty : Heap := fun _ => none

/-- A singleton heap mapping address `l` to value `v`. -/
def hSingle (l : Nat) (v : Int) : Heap :=
  fun l' => if l' = l then some v else none

/-- Pointwise update of a heap at address `l`. -/
def hUpdate (h : Heap) (l : Nat) (ov : Option Int) : Heap :=
  fun l' => if l' = l then ov else h l'

/-- Two partial heaps are disjoint iff no address is allocated in both. -/
def Disjoint (h₁ h₂ : Heap) : Prop :=
  ∀ l, h₁ l = none ∨ h₂ l = none

/-- Left-biased union of partial heaps (symmetric on disjoint heaps). -/
def hUnion (h₁ h₂ : Heap) : Heap :=
  fun l =>
    match h₁ l with
    | some v => some v
    | none   => h₂ l

theorem disjoint_symm {h₁ h₂ : Heap} (hd : Disjoint h₁ h₂) : Disjoint h₂ h₁ := by
  intro l
  cases hd l with
  | inl h => exact Or.inr h
  | inr h => exact Or.inl h

theorem disjoint_empty_left (h : Heap) : Disjoint hEmpty h := by
  intro _
  exact Or.inl rfl

theorem disjoint_empty_right (h : Heap) : Disjoint h hEmpty := by
  intro _
  exact Or.inr rfl

theorem hUnion_empty_left (h : Heap) : hUnion hEmpty h = h := by
  funext l
  rfl

theorem hUnion_empty_right (h : Heap) : hUnion h hEmpty = h := by
  funext l
  simp only [hUnion, hEmpty]
  cases h l <;> rfl

theorem hUnion_comm {h₁ h₂ : Heap} (hd : Disjoint h₁ h₂) :
    hUnion h₁ h₂ = hUnion h₂ h₁ := by
  funext l
  simp only [hUnion]
  cases hd l with
  | inl h1 =>
    rw [h1]
    cases h₂ l <;> rfl
  | inr h2 =>
    rw [h2]
    cases h₁ l <;> rfl

theorem hUnion_assoc (h₁ h₂ h₃ : Heap) :
    hUnion (hUnion h₁ h₂) h₃ = hUnion h₁ (hUnion h₂ h₃) := by
  funext l
  simp only [hUnion]
  cases h₁ l <;> rfl

theorem disjoint_union_left {h₁ h₂ h₃ : Heap}
    (h12 : Disjoint h₁ h₂) (h13 : Disjoint h₁ h₃) :
    Disjoint h₁ (hUnion h₂ h₃) := by
  intro l
  cases h12 l with
  | inl h1 => exact Or.inl h1
  | inr h2 =>
    cases h13 l with
    | inl h1 => exact Or.inl h1
    | inr h3 =>
      right
      simp only [hUnion, h2, h3]

theorem disjoint_union_right {h₁ h₂ h₃ : Heap}
    (h13 : Disjoint h₁ h₃) (h23 : Disjoint h₂ h₃) :
    Disjoint (hUnion h₁ h₂) h₃ := by
  exact disjoint_symm (disjoint_union_left (disjoint_symm h13) (disjoint_symm h23))

theorem disjoint_of_union_left {h₁ h₂ h₃ : Heap}
    (hd : Disjoint (hUnion h₁ h₂) h₃) : Disjoint h₁ h₃ := by
  intro l
  cases hd l with
  | inl hu =>
    simp only [hUnion] at hu
    cases h1 : h₁ l with
    | none => exact Or.inl rfl
    | some v =>
      rw [h1] at hu
      cases hu
  | inr h3 => exact Or.inr h3

theorem disjoint_of_union_right {h₁ h₂ h₃ : Heap}
    (hd : Disjoint (hUnion h₁ h₂) h₃) : Disjoint h₂ h₃ := by
  intro l
  cases hd l with
  | inl hu =>
    simp only [hUnion] at hu
    cases h1 : h₁ l with
    | none =>
      rw [h1] at hu
      exact Or.inl hu
    | some v =>
      rw [h1] at hu
      cases hu
  | inr h3 => exact Or.inr h3

theorem disjoint_some_none {h₁ h₂ : Heap} {l : Nat} {v : Int}
    (hd : Disjoint h₁ h₂) (h1 : h₁ l = some v) : h₂ l = none := by
  cases hd l with
  | inl hn => rw [h1] at hn; cases hn
  | inr h2 => exact h2

theorem hUpdate_single (l : Nat) (v v' : Int) :
    hUpdate (hSingle l v) l (some v') = hSingle l v' := by
  funext l'
  simp only [hUpdate, hSingle]
  split <;> rfl

theorem hUpdate_single_none (l : Nat) (v : Int) :
    hUpdate (hSingle l v) l none = hEmpty := by
  funext l'
  simp only [hUpdate, hSingle, hEmpty]
  split <;> rfl

theorem hUpdate_empty_some (l : Nat) (v : Int) :
    hUpdate hEmpty l (some v) = hSingle l v := by
  funext l'
  simp only [hUpdate, hEmpty, hSingle]

theorem hUpdate_union_left {h₁ h₂ : Heap} {l : Nat} (ov : Option Int)
    (h2none : h₂ l = none) :
    hUpdate (hUnion h₁ h₂) l ov = hUnion (hUpdate h₁ l ov) h₂ := by
  funext l'
  simp only [hUpdate, hUnion]
  by_cases hEq : l' = l
  · subst hEq
    simp only [↓reduceIte]
    cases ov with
    | none => exact h2none.symm
    | some v => rfl
  · simp only [hEq, ↓reduceIte]

theorem disjoint_update_left {h₁ h₂ : Heap} {l : Nat} (ov : Option Int)
    (hd : Disjoint h₁ h₂) (h2none : h₂ l = none) :
    Disjoint (hUpdate h₁ l ov) h₂ := by
  intro l'
  by_cases hEq : l' = l
  · subst hEq
    exact Or.inr h2none
  · simp only [hUpdate, hEq, ↓reduceIte]
    exact hd l'

/-! ## 2. Separation Logic Assertions (`HProp`) -/

/-- A separation logic assertion is a predicate on partial heaps. -/
abbrev HProp := Heap → Prop

/-- Empty heap assertion: the heap is empty. -/
def emp : HProp := fun h => h = hEmpty

/-- Points-to assertion `l ↦ v`: the heap is the singleton mapping `l` to `v`. -/
def ptsTo (l : Nat) (v : Int) : HProp := fun h => h = hSingle l v

/-- Separating conjunction `P * Q`: the heap splits into disjoint `h₁` and `h₂`
    satisfying `P` and `Q` respectively. -/
def sepConj (P Q : HProp) : HProp :=
  fun h => ∃ h₁ h₂, Disjoint h₁ h₂ ∧ h = hUnion h₁ h₂ ∧ P h₁ ∧ Q h₂

/-- Magic wand (separating implication) `P -* Q`: extending the heap with any
    disjoint heap satisfying `P` yields a heap satisfying `Q`. -/
def wand (P Q : HProp) : HProp :=
  fun h => ∀ h₁, Disjoint h h₁ → P h₁ → Q (hUnion h h₁)

/-- Pure proposition embedded in separation logic (holds on the empty heap). -/
def pure (p : Prop) : HProp := fun h => p ∧ h = hEmpty

/-- Entailment between separation logic assertions: `P ⊢ Q`. -/
def entails (P Q : HProp) : Prop := ∀ h, P h → Q h

scoped infixr:35 " ∗ " => sepConj
scoped infixr:30 " -∗ " => wand
scoped infix:25 " ⊢ " => entails
scoped notation:40 l " ↦ " v => ptsTo l v

theorem entails_refl (P : HProp) : P ⊢ P := fun _ hp => hp

theorem entails_trans {P Q R : HProp} (h1 : P ⊢ Q) (h2 : Q ⊢ R) : P ⊢ R :=
  fun h hp => h2 h (h1 h hp)

theorem sepConj_mono {P P' Q Q' : HProp}
    (hP : P ⊢ P') (hQ : Q ⊢ Q') : (P ∗ Q) ⊢ (P' ∗ Q') := by
  intro h ⟨h₁, h₂, hd, hu, hp, hq⟩
  exact ⟨h₁, h₂, hd, hu, hP h₁ hp, hQ h₂ hq⟩

/-! ## 3. Commutative Monoid Laws for `∗` and `emp` -/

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
  · rintro ⟨h₁₂, h₃, hd12_3, hu1, ⟨h₁, h₂, hd12, hu2, hp, hq⟩, hr⟩
    subst hu2
    have hd13 : Disjoint h₁ h₃ := disjoint_of_union_left hd12_3
    have hd23 : Disjoint h₂ h₃ := disjoint_of_union_right hd12_3
    have hd1_23 : Disjoint h₁ (hUnion h₂ h₃) := disjoint_union_left hd12 hd13
    exact ⟨h₁, hUnion h₂ h₃, hd1_23, by rw [hu1, hUnion_assoc], hp,
           ⟨h₂, h₃, hd23, rfl, hq, hr⟩⟩
  · rintro ⟨h₁, h₂₃, hd1_23, hu1, hp, ⟨h₂, h₃, hd23, hu2, hq, hr⟩⟩
    subst hu2
    have hd12 : Disjoint h₁ h₂ := disjoint_symm (disjoint_of_union_left (disjoint_symm hd1_23))
    have hd13 : Disjoint h₁ h₃ := disjoint_symm (disjoint_of_union_right (disjoint_symm hd1_23))
    have hd12_3 : Disjoint (hUnion h₁ h₂) h₃ := disjoint_union_right hd13 hd23
    exact ⟨hUnion h₁ h₂, h₃, hd12_3, by rw [hu1, hUnion_assoc],
           ⟨h₁, h₂, hd12, rfl, hp, hq⟩, hr⟩

theorem sepConj_emp_left (P : HProp) : (emp ∗ P) = P := by
  funext h
  apply propext
  constructor
  · rintro ⟨h₁, h₂, _, hu, hemp, hp⟩
    rw [emp] at hemp
    subst hemp
    rw [hu, hUnion_empty_left]
    exact hp
  · intro hp
    exact ⟨hEmpty, h, disjoint_empty_left h, (hUnion_empty_left h).symm, rfl, hp⟩

theorem sepConj_emp_right (P : HProp) : (P ∗ emp) = P := by
  rw [sepConj_comm, sepConj_emp_left]

theorem sepConj_pure_left (p : Prop) (Q : HProp) (h : Heap) :
    (pure p ∗ Q) h ↔ p ∧ Q h := by
  constructor
  · rintro ⟨h₁, h₂, _, hu, ⟨hp, hemp⟩, hq⟩
    subst hemp
    rw [hu, hUnion_empty_left]
    exact ⟨hp, hq⟩
  · rintro ⟨hp, hq⟩
    exact ⟨hEmpty, h, disjoint_empty_left h, (hUnion_empty_left h).symm, ⟨hp, rfl⟩, hq⟩

/-! ## 4. Magic Wand Adjunction & Exclusive Points-To -/

/-- Residuation / Adjunction law for the Magic Wand: `(P * Q) ⊢ R ↔ P ⊢ (Q -* R)`. -/
theorem wand_adjunction (P Q R : HProp) :
    ((P ∗ Q) ⊢ R) ↔ (P ⊢ (Q -∗ R)) := by
  constructor
  · intro hPQR h₁ hp h₂ hd hq
    exact hPQR (hUnion h₁ h₂) ⟨h₁, h₂, hd, rfl, hp, hq⟩
  · intro hP_QR h ⟨h₁, h₂, hd, hu, hp, hq⟩
    rw [hu]
    exact hP_QR h₁ hp h₂ hd hq

/-- Modus ponens for the Magic Wand: `(P -* Q) * P ⊢ Q`. -/
theorem wand_modus_ponens (P Q : HProp) : ((P -∗ Q) ∗ P) ⊢ Q := by
  exact (wand_adjunction (P -∗ Q) P Q).mpr (entails_refl (P -∗ Q))

/-- Exclusive ownership: no heap can simultaneously satisfy `l ↦ v₁ ∗ l ↦ v₂`. -/
theorem ptsTo_disjoint (l : Nat) (v₁ v₂ : Int) (h : Heap) :
    ((l ↦ v₁) ∗ (l ↦ v₂)) h → False := by
  rintro ⟨h₁, h₂, hd, _, hp1, hp2⟩
  rw [ptsTo] at hp1 hp2
  subst hp1; subst hp2
  cases hd l with
  | inl h1 =>
    simp [hSingle] at h1
  | inr h2 =>
    simp [hSingle] at h2

/-- Disjoint points-to assertions imply distinct addresses. -/
theorem ptsTo_disjoint_neq {l₁ l₂ : Nat} {v₁ v₂ : Int} {h : Heap}
    (hp : ((l₁ ↦ v₁) ∗ (l₂ ↦ v₂)) h) : l₁ ≠ l₂ := by
  intro hEq
  subst hEq
  exact ptsTo_disjoint l₁ v₁ v₂ h hp

/-! ## 5. Heap Command Language & Local-Action Operational Semantics -/

/-- Simple imperative heap command language. -/
inductive HCmd where
  | skip  : HCmd
  | seq   : HCmd → HCmd → HCmd
  | write : Nat → Int → HCmd
  | alloc : Nat → Int → HCmd
  | free  : Nat → HCmd
  deriving Repr

/-- Big-step operational semantics `HStep : HCmd → Heap → Option Heap`.
    Returning `none` denotes a memory fault (accessing unallocated memory,
    double-free, or allocating an already-occupied address). -/
def HStep : HCmd → Heap → Option Heap
  | .skip, h => some h
  | .seq c₁ c₂, h =>
      match HStep c₁ h with
      | some h' => HStep c₂ h'
      | none    => none
  | .write l v, h =>
      match h l with
      | some _ => some (hUpdate h l (some v))
      | none   => none
  | .alloc l v, h =>
      match h l with
      | none   => some (hUpdate h l (some v))
      | some _ => none
  | .free l, h =>
      match h l with
      | some _ => some (hUpdate h l none)
      | none   => none

/-- **Locality / Frame Property** (Reynolds / O'Hearn / Yang):
    If command `c` succeeds on `h₁` producing `h₁'`, then for any disjoint frame `h₂`,
    `h₁'` remains disjoint from `h₂` and `c` succeeds on `h₁ ∪ h₂` producing `h₁' ∪ h₂`
    without touching `h₂`. -/
def IsLocal (c : HCmd) : Prop :=
  ∀ h₁ h₂ h₁', Disjoint h₁ h₂ → HStep c h₁ = some h₁' →
    Disjoint h₁' h₂ ∧ HStep c (hUnion h₁ h₂) = some (hUnion h₁' h₂)

theorem isLocal_skip : IsLocal .skip := by
  intro h₁ h₂ h₁' hd hstep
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
  | some v₀ =>
    rw [h1l] at hstep
    simp only [Option.some.injEq] at hstep
    subst hstep
    have h2l : h₂ l = none := disjoint_some_none hd h1l
    refine ⟨disjoint_update_left (some v) hd h2l, ?_⟩
    simp only [HStep, hUnion, h1l]
    rw [hUpdate_union_left (some v) h2l]

theorem isLocal_free (l : Nat) : IsLocal (.free l) := by
  intro h₁ h₂ h₁' hd hstep
  simp only [HStep] at hstep
  cases h1l : h₁ l with
  | none =>
    rw [h1l] at hstep
    cases hstep
  | some v₀ =>
    rw [h1l] at hstep
    simp only [Option.some.injEq] at hstep
    subst hstep
    have h2l : h₂ l = none := disjoint_some_none hd h1l
    refine ⟨disjoint_update_left none hd h2l, ?_⟩
    simp only [HStep, hUnion, h1l]
    rw [hUpdate_union_left none h2l]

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
    refine ⟨hd', ?_⟩
    simp only [HStep, hstep1, hstep2]

/-- Classic Separation Logic insight: deterministic fixed-address `alloc l v` is NOT
    unconditionally local, because a disjoint frame `h₂` may already own address `l`. -/
theorem alloc_not_local (l : Nat) (v : Int) : ¬ IsLocal (.alloc l v) := by
  intro hloc
  have hd : Disjoint hEmpty (hSingle l 0) := disjoint_empty_left (hSingle l 0)
  have hstep : HStep (.alloc l v) hEmpty = some (hSingle l v) := by
    simp only [HStep, hEmpty, hUpdate_empty_some]
  have ⟨hd', _⟩ := hloc hEmpty (hSingle l 0) (hSingle l v) hd hstep
  cases hd' l with
  | inl h1 => simp [hSingle] at h1
  | inr h2 => simp [hSingle] at h2

/-! ## 6. Separation Logic Hoare Triples & Soundness of the Frame Rule -/

/-- Total-correctness / fault-avoiding Separation Logic Hoare triple:
    for every heap `h` satisfying `P`, command `c` does not fault and produces
    some heap `h'` satisfying `Q`. -/
def Triple (P : HProp) (c : HCmd) (Q : HProp) : Prop :=
  ∀ h, P h → ∃ h', HStep c h = some h' ∧ Q h'

/-- **Reynolds / O'Hearn Frame Rule Soundness**:
    For any local command `c`, if `Triple P c Q` holds, then `Triple (P * R) c (Q * R)`
    holds for any frame invariant `R`. -/
theorem frame_rule_sound (c : HCmd) (P Q R : HProp)
    (hloc : IsLocal c)
    (ht : Triple P c Q) :
    Triple (P ∗ R) c (Q ∗ R) := by
  intro h ⟨h₁, h₂, hd, hu, hp, hr⟩
  obtain ⟨h₁', hstep1, hq⟩ := ht h₁ hp
  obtain ⟨hd', hstep12⟩ := hloc h₁ h₂ h₁' hd hstep1
  refine ⟨hUnion h₁' h₂, ?_, ⟨h₁', h₂, hd', rfl, hq, hr⟩⟩
  rw [hu]
  exact hstep12

/-- Soundness of the small-footprint write axiom: `{l ↦ v} write l v' {l ↦ v'}`. -/
theorem write_rule_sound (l : Nat) (v v' : Int) :
    Triple (ptsTo l v) (.write l v') (ptsTo l v') := by
  intro h hp
  rw [ptsTo] at hp
  subst hp
  refine ⟨hSingle l v', ?_, rfl⟩
  simp only [HStep, hSingle, ↓reduceIte]
  rw [hUpdate_single]

/-- Soundness of the small-footprint free axiom: `{l ↦ v} free l {emp}`. -/
theorem free_rule_sound (l : Nat) (v : Int) :
    Triple (ptsTo l v) (.free l) emp := by
  intro h hp
  rw [ptsTo] at hp
  subst hp
  refine ⟨hEmpty, ?_, rfl⟩
  simp only [HStep, hSingle, ↓reduceIte]
  rw [hUpdate_single_none]

/-- Soundness of the small-footprint alloc axiom: `{emp} alloc l v {l ↦ v}`. -/
theorem alloc_rule_sound (l : Nat) (v : Int) :
    Triple emp (.alloc l v) (ptsTo l v) := by
  intro h hp
  rw [emp] at hp
  subst hp
  refine ⟨hSingle l v, ?_, rfl⟩
  simp only [HStep, hEmpty]
  rw [hUpdate_empty_some]

/-- Framed allocation soundness when address `l` is fresh with respect to frame `R`. -/
theorem alloc_frame_fresh_sound (l : Nat) (v : Int) (R : HProp)
    (hfresh : ∀ h, R h → h l = none) :
    Triple (emp ∗ R) (.alloc l v) ((ptsTo l v) ∗ R) := by
  intro h ⟨h₁, h₂, _, hu, hemp, hr⟩
  rw [emp] at hemp
  subst hemp
  have h2l : h₂ l = none := hfresh h₂ hr
  have hd' : Disjoint (hSingle l v) h₂ := by
    intro l'
    by_cases hEq : l' = l
    · subst hEq; exact Or.inr h2l
    · left; simp [hSingle, hEq]
  refine ⟨hUnion (hSingle l v) h₂, ?_, ⟨hSingle l v, h₂, hd', rfl, rfl, hr⟩⟩
  rw [hu, hUnion_empty_left]
  simp only [HStep, h2l]
  congr 1
  funext l'
  simp only [hUpdate, hUnion, hSingle]
  split <;> rfl

/-- Soundness of `skip`. -/
theorem skip_rule_sound (P : HProp) : Triple P .skip P := by
  intro h hp
  exact ⟨h, rfl, hp⟩

/-- Soundness of sequential composition. -/
theorem seq_rule_sound {P Q R : HProp} {c₁ c₂ : HCmd}
    (ht₁ : Triple P c₁ Q) (ht₂ : Triple Q c₂ R) :
    Triple P (.seq c₁ c₂) R := by
  intro h hp
  obtain ⟨h₁, hstep1, hq⟩ := ht₁ h hp
  obtain ⟨h₂, hstep2, hr⟩ := ht₂ h₁ hq
  refine ⟨h₂, ?_, hr⟩
  simp only [HStep, hstep1, hstep2]

/-- Soundness of the Rule of Consequence. -/
theorem conseq_rule_sound {P P' Q Q' : HProp} {c : HCmd}
    (hP : P ⊢ P') (ht : Triple P' c Q') (hQ : Q' ⊢ Q) :
    Triple P c Q := by
  intro h hp
  obtain ⟨h', hstep, hq'⟩ := ht h (hP h hp)
  exact ⟨h', hstep, hQ h' hq'⟩

/-- End-to-end framed mutation example: mutating `l₁` from `v₁` to `v₁'` leaves
    disjoint cell `l₂ ↦ v₂` untouched via `frame_rule_sound` + `write_rule_sound`. -/
theorem write_framed_example (l₁ l₂ : Nat) (v₁ v₁' v₂ : Int) :
    Triple ((l₁ ↦ v₁) ∗ (l₂ ↦ v₂)) (.write l₁ v₁') ((l₁ ↦ v₁') ∗ (l₂ ↦ v₂)) :=
  frame_rule_sound (.write l₁ v₁') (l₁ ↦ v₁) (l₁ ↦ v₁') (l₂ ↦ v₂)
    (isLocal_write l₁ v₁') (write_rule_sound l₁ v₁ v₁')

end Gift39

/-! ## 7. Axiom Verification -/

#print axioms Gift39.sepConj_comm
#print axioms Gift39.sepConj_assoc
#print axioms Gift39.sepConj_emp_left
#print axioms Gift39.sepConj_emp_right
#print axioms Gift39.wand_adjunction
#print axioms Gift39.wand_modus_ponens
#print axioms Gift39.ptsTo_disjoint
#print axioms Gift39.ptsTo_disjoint_neq
#print axioms Gift39.isLocal_skip
#print axioms Gift39.isLocal_write
#print axioms Gift39.isLocal_free
#print axioms Gift39.isLocal_seq
#print axioms Gift39.alloc_not_local
#print axioms Gift39.frame_rule_sound
#print axioms Gift39.write_rule_sound
#print axioms Gift39.free_rule_sound
#print axioms Gift39.alloc_rule_sound
#print axioms Gift39.alloc_frame_fresh_sound
#print axioms Gift39.skip_rule_sound
#print axioms Gift39.seq_rule_sound
#print axioms Gift39.conseq_rule_sound
#print axioms Gift39.write_framed_example
