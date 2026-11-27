-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-
  Gift46_ReynoldsParametricityFreeTheorems.lean
  =============================================================================
  Reynolds Relational Parametricity & Wadler's Free Theorems
  (Foundations of Gift's Parametric Generics & Zero-Escape Abstractions)

  Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib,
  zero `sorry`, zero custom `axiom`, zero `admit`).

  Contents:
    1. Core Binary Relations & Relational Algebra (Rel, GraphRel, EqRel, CompRel, ConvRel)
    2. Functorial Relation Liftings (ListRel, OptionRel, ProdRel) & Graph Characterizations
    3. Reynolds Relational Parametricity Predicates (ParamId, ParamConst, ParamList,
       ParamListBinOp, ParamOption, ParamChurchList, ParamAbstractPkg)
    4. Wadler's Free Theorems:
         - free_theorem_id                  (Identity Free Theorem)
         - free_theorem_bool_choice         (Binary Choice / No Fabrication)
         - free_theorem_bool_uniform        (Global Church Boolean Uniformity)
         - free_theorem_list_map_comm       (List Naturality / Map Commutation)
         - free_theorem_list_subset         (List Element Subset / No Fabrication)
         - free_theorem_list_length_map_inv (Length Invariance under Map)
         - free_theorem_list_empty_preserved
         - free_theorem_list_pred_preserved
         - free_theorem_list_singleton_elems
         - free_theorem_list_binop_map_comm
         - free_theorem_list_binop_subset
         - free_theorem_option_map_comm
         - free_theorem_option_none_preserved
         - free_theorem_option_subset
         - free_theorem_church_list_fusion  (Wadler's foldr / Church-List Fusion)
         - representation_independence_zero_escape (Reynolds Abstraction Theorem)
    5. Non-Vacuity Witnesses (id, fst, snd, List.reverse, List.append)
    6. Axiom Audit (`#print axioms` for every major theorem)
-/

namespace Gift.Parametricity

/-!
## 1. Core Binary Relations & Relational Algebra
-/

/-- Binary relation between types `A` and `B`. -/
abbrev Rel (A B : Type) : Type := A → B → Prop

/-- Graph relation of a function `f : A → B`: relates `a` to `b` iff `b = f a`. -/
def GraphRel {A B : Type} (f : A → B) : Rel A B :=
  fun a b => b = f a

/-- Equality (diagonal) relation on `A`. -/
def EqRel (A : Type) : Rel A A :=
  fun a b => a = b

/-- Relational composition: `(R ; S) a c ↔ ∃ b, R a b ∧ S b c`. -/
def CompRel {A B C : Type} (R : Rel A B) (S : Rel B C) : Rel A C :=
  fun a c => ∃ b, R a b ∧ S b c

/-- Converse (transpose) of a binary relation. -/
def ConvRel {A B : Type} (R : Rel A B) : Rel B A :=
  fun b a => R a b

/-- Diagonal predicate relation: relates `a` to `b` iff `a = b` and `P a`. -/
def PredDiagRel {A : Type} (P : A → Prop) : Rel A A :=
  fun a b => a = b ∧ P a

/-- Right-predicate relation: relates any `a` to `b` iff `P b`. -/
def RightPredRel {A B : Type} (P : B → Prop) : Rel A B :=
  fun _ b => P b

theorem graphRel_id {A : Type} (a b : A) :
    GraphRel (fun x : A => x) a b ↔ EqRel A b a :=
  Iff.rfl

theorem compRel_graphRel {A B C : Type} (f : A → B) (g : B → C) (a : A) (c : C) :
    CompRel (GraphRel f) (GraphRel g) a c ↔ GraphRel (fun x => g (f x)) a c := by
  constructor
  · rintro ⟨b, hb, hc⟩
    rw [hc, hb]
    rfl
  · intro hc
    exact ⟨f a, rfl, hc⟩

/-!
## 2. Functorial Relation Liftings (`ListRel`, `OptionRel`, `ProdRel`)
-/

/-- Elementwise relation lifting for `List` (requires equal length and pairwise `R`). -/
inductive ListRel {A B : Type} (R : Rel A B) : List A → List B → Prop where
  | nil : ListRel R [] []
  | cons {a b xs ys} : R a b → ListRel R xs ys → ListRel R (a :: xs) (b :: ys)

/-- Relation lifting for `Option`. -/
inductive OptionRel {A B : Type} (R : Rel A B) : Option A → Option B → Prop where
  | none : OptionRel R none none
  | some {a b} : R a b → OptionRel R (some a) (some b)

/-- Relation lifting for `Prod`. -/
def ProdRel {A₁ B₁ A₂ B₂ : Type} (R₁ : Rel A₁ B₁) (R₂ : Rel A₂ B₂) :
    Rel (A₁ × A₂) (B₁ × B₂) :=
  fun p q => R₁ p.1 q.1 ∧ R₂ p.2 q.2

/-- `ListRel` preserves list length. -/
theorem listRel_length {A B : Type} {R : Rel A B} {xs : List A} {ys : List B}
    (h : ListRel R xs ys) : xs.length = ys.length := by
  induction h with
  | nil => rfl
  | cons _ _ ih => simp [ih]

/-- `ListRel` of `EqRel` is equality. -/
theorem listRel_eq_iff {A : Type} (xs ys : List A) :
    ListRel (EqRel A) xs ys ↔ xs = ys := by
  constructor
  · intro h
    induction h with
    | nil => rfl
    | cons hab _ ih =>
      cases hab
      cases ih
      rfl
  · intro h
    cases h
    induction xs with
    | nil => exact ListRel.nil
    | cons a as ih => exact ListRel.cons rfl ih

/-- Fundamental Graph-Lifting Lemma for `List`:
    `ListRel (GraphRel g) xs ys ↔ ys = List.map g xs`. -/
theorem listRel_graphRel_iff {A B : Type} (g : A → B) (xs : List A) (ys : List B) :
    ListRel (GraphRel g) xs ys ↔ ys = List.map g xs := by
  constructor
  · intro h
    induction h with
    | nil => rfl
    | cons hab _ ih =>
      cases hab
      cases ih
      rfl
  · intro h
    cases h
    induction xs with
    | nil => exact ListRel.nil
    | cons a as ih => exact ListRel.cons rfl ih

/-- Every list is related to its own `List.map g` image under `GraphRel g`. -/
theorem listRel_graphRel_map {A B : Type} (g : A → B) (xs : List A) :
    ListRel (GraphRel g) xs (List.map g xs) :=
  (listRel_graphRel_iff g xs (List.map g xs)).mpr rfl

/-- `ListRel` is closed under `List.append`. -/
theorem listRel_append {A B : Type} {R : Rel A B}
    {xs₁ xs₂ : List A} {ys₁ ys₂ : List B}
    (h₁ : ListRel R xs₁ ys₁) (h₂ : ListRel R xs₂ ys₂) :
    ListRel R (xs₁ ++ xs₂) (ys₁ ++ ys₂) := by
  induction h₁ with
  | nil => exact h₂
  | cons hab _ ih => exact ListRel.cons hab ih

/-- `ListRel` is closed under `List.reverseAux`. -/
theorem listRel_reverseAux {A B : Type} {R : Rel A B}
    {xs accX : List A} {ys accY : List B}
    (h : ListRel R xs ys) (hacc : ListRel R accX accY) :
    ListRel R (List.reverseAux xs accX) (List.reverseAux ys accY) := by
  induction h generalizing accX accY with
  | nil => exact hacc
  | cons hab _ ih => exact ih (ListRel.cons hab hacc)

/-- `ListRel` is closed under `List.reverse`. -/
theorem listRel_reverse {A B : Type} {R : Rel A B} {xs : List A} {ys : List B}
    (h : ListRel R xs ys) : ListRel R xs.reverse ys.reverse :=
  listRel_reverseAux h ListRel.nil

/-- Lifting a unary predicate to `ListRel (RightPredRel P)` (forward direction). -/
theorem listRel_rightPred_refl {A : Type} (P : A → Prop) (xs : List A)
    (h : ∀ x, x ∈ xs → P x) : ListRel (RightPredRel P) xs xs := by
  induction xs with
  | nil => exact ListRel.nil
  | cons a as ih =>
    apply ListRel.cons
    · exact h a (List.Mem.head as)
    · exact ih (fun x hx => h x (List.Mem.tail a hx))

/-- Extracting a unary predicate from `ListRel (RightPredRel P)` (elimination). -/
theorem listRel_rightPred_elim {A B : Type} {P : B → Prop} {xs : List A} {ys : List B}
    (h : ListRel (RightPredRel P) xs ys) : ∀ y, y ∈ ys → P y := by
  induction h with
  | nil =>
    intro y hy
    cases hy
  | cons hab _ ih =>
    intro y hy
    cases hy with
    | head => exact hab
    | tail _ hmem => exact ih y hmem

/-- Fundamental Graph-Lifting Lemma for `Option`:
    `OptionRel (GraphRel g) ox oy ↔ oy = Option.map g ox`. -/
theorem optionRel_graphRel_iff {A B : Type} (g : A → B) (ox : Option A) (oy : Option B) :
    OptionRel (GraphRel g) ox oy ↔ oy = Option.map g ox := by
  constructor
  · intro h
    cases h with
    | none => rfl
    | some hab =>
      cases hab
      rfl
  · intro h
    cases h
    cases ox with
    | none => exact OptionRel.none
    | some a => exact OptionRel.some rfl

/-!
## 3. Reynolds Relational Parametricity Conditions
-/

/-- Relational parametricity for polymorphic unary functions `∀ α, α → α`. -/
def ParamId (F : ∀ α : Type, α → α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (a : A) (b : B),
    R a b → R (F A a) (F B b)

/-- Relational parametricity for polymorphic binary selectors `∀ α, α → α → α`. -/
def ParamConst (F : ∀ α : Type, α → α → α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (a₁ : A) (b₁ : B) (a₂ : A) (b₂ : B),
    R a₁ b₁ → R a₂ b₂ → R (F A a₁ a₂) (F B b₁ b₂)

/-- Relational parametricity for polymorphic list endomorphisms `∀ α, List α → List α`. -/
def ParamList (F : ∀ α : Type, List α → List α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (xs : List A) (ys : List B),
    ListRel R xs ys → ListRel R (F A xs) (F B ys)

/-- Relational parametricity for polymorphic binary list operations `∀ α, List α → List α → List α`. -/
def ParamListBinOp (F : ∀ α : Type, List α → List α → List α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (xs₁ xs₂ : List A) (ys₁ ys₂ : List B),
    ListRel R xs₁ ys₁ → ListRel R xs₂ ys₂ → ListRel R (F A xs₁ xs₂) (F B ys₁ ys₂)

/-- Relational parametricity for polymorphic option endomorphisms `∀ α, Option α → Option α`. -/
def ParamOption (F : ∀ α : Type, Option α → Option α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (ox : Option A) (oy : Option B),
    OptionRel R ox oy → OptionRel R (F A ox) (F B oy)

/-- Relational parametricity for Church-encoded lists `∀ β, (α → β → β) → β → β`. -/
def ParamChurchList {α : Type} (C : ∀ β : Type, (α → β → β) → β → β) : Prop :=
  ∀ {B₁ B₂ : Type} (R : Rel B₁ B₂)
    (c₁ : α → B₁ → B₁) (c₂ : α → B₂ → B₂) (n₁ : B₁) (n₂ : B₂),
    (∀ a b₁ b₂, R b₁ b₂ → R (c₁ a b₁) (c₂ a b₂)) →
    R n₁ n₂ →
    R (C B₁ c₁ n₁) (C B₂ c₂ n₂)

/-- Relational parametricity for a polymorphic client consuming an abstract type
    (opaque representation `S`, initial state `init : S`, step `step : S → S`,
    and observable projection `obs : S → O`). Models Gift's zero-escape abstractions. -/
def ParamAbstractClient (O : Type)
    (Client : ∀ S : Type, S → (S → S) → (S → O) → O) : Prop :=
  ∀ {S₁ S₂ : Type} (R : Rel S₁ S₂)
    (init₁ : S₁) (init₂ : S₂)
    (step₁ : S₁ → S₁) (step₂ : S₂ → S₂)
    (obs₁ : S₁ → O) (obs₂ : S₂ → O),
    R init₁ init₂ →
    (∀ s₁ s₂, R s₁ s₂ → R (step₁ s₁) (step₂ s₂)) →
    (∀ s₁ s₂, R s₁ s₂ → obs₁ s₁ = obs₂ s₂) →
    Client S₁ init₁ step₁ obs₁ = Client S₂ init₂ step₂ obs₂

/-!
## 4. Wadler's Free Theorems (Zero `sorry`, Zero Custom Axioms)
-/

/-- **Wadler's Identity Free Theorem**:
    Any relationally parametric function `F : ∀ α, α → α` MUST be the identity function. -/
theorem free_theorem_id
    (F : ∀ α : Type, α → α) (hF : ParamId F) :
    ∀ (α : Type) (x : α), F α x = x := by
  intro α x
  exact hF (RightPredRel (fun b : α => b = x)) x x rfl

/-- **Wadler's Binary Choice Free Theorem (Pointwise No-Fabrication)**:
    Any relationally parametric function `F : ∀ α, α → α → α` can only return
    its first or second argument — it can never fabricate a new value. -/
theorem free_theorem_bool_choice
    (F : ∀ α : Type, α → α → α) (hF : ParamConst F) :
    ∀ (α : Type) (x y : α), F α x y = x ∨ F α x y = y := by
  intro α x y
  exact hF (RightPredRel (fun b : α => b = x ∨ b = y)) x x y y (Or.inl rfl) (Or.inr rfl)

/-- **Wadler's Church Boolean Global Uniformity Free Theorem**:
    Even stronger than `free_theorem_bool_choice`: any parametric `F : ∀ α, α → α → α`
    is globally uniform across ALL types — either ALWAYS the first projection or
    ALWAYS the second projection! -/
theorem free_theorem_bool_uniform
    (F : ∀ α : Type, α → α → α) (hF : ParamConst F) :
    (∀ (α : Type) (x y : α), F α x y = x) ∨
    (∀ (α : Type) (x y : α), F α x y = y) := by
  cases hbool : F Bool true false with
  | true =>
    left
    intro α x y
    let g : Bool → α := fun b => if b then x else y
    have hrel := hF (GraphRel g) true x false y rfl rfl
    change F α x y = g (F Bool true false) at hrel
    rw [hbool] at hrel
    exact hrel
  | false =>
    right
    intro α x y
    let g : Bool → α := fun b => if b then x else y
    have hrel := hF (GraphRel g) true x false y rfl rfl
    change F α x y = g (F Bool true false) at hrel
    rw [hbool] at hrel
    exact hrel

/-- **Wadler's List Naturality Free Theorem**:
    Any relationally parametric list function `F : ∀ α, List α → List α`
    commutes with `List.map g` for ANY function `g : A → B` and ANY list `xs : List A`. -/
theorem free_theorem_list_map_comm
    (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {A B : Type} (g : A → B) (xs : List A) :
    List.map g (F A xs) = F B (List.map g xs) := by
  have hrel : ListRel (GraphRel g) (F A xs) (F B (List.map g xs)) :=
    hF (GraphRel g) xs (List.map g xs) (listRel_graphRel_map g xs)
  exact ((listRel_graphRel_iff g (F A xs) (F B (List.map g xs))).mp hrel).symm

/-- **Wadler's List Element-Subset Free Theorem (No-Fabrication)**:
    For any relationally parametric `F : ∀ α, List α → List α`, every element
    appearing in `F α xs` MUST already appear in `xs` — `F` cannot conjure
    elements out of thin air. -/
theorem free_theorem_list_subset
    (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {α : Type} (xs : List α) :
    ∀ y, y ∈ F α xs → y ∈ xs := by
  have hin : ListRel (RightPredRel (fun b : α => b ∈ xs)) xs xs :=
    listRel_rightPred_refl (fun b => b ∈ xs) xs (fun _ hx => hx)
  have hout : ListRel (RightPredRel (fun b : α => b ∈ xs)) (F α xs) (F α xs) :=
    hF (RightPredRel (fun b : α => b ∈ xs)) xs xs hin
  exact listRel_rightPred_elim hout

/-- **Corollary — List Invariant / Predicate Preservation**:
    If every element of `xs` satisfies predicate `P`, then every element of `F α xs`
    satisfies `P`. -/
theorem free_theorem_list_pred_preserved
    (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {α : Type} (P : α → Prop) (xs : List α)
    (hxs : ∀ x, x ∈ xs → P x) :
    ∀ y, y ∈ F α xs → P y :=
  fun y hy => hxs y (free_theorem_list_subset F hF xs y hy)

/-- **Corollary — Empty List Preservation**:
    Any parametric `F : ∀ α, List α → List α` MUST map `[]` to `[]`. -/
theorem free_theorem_list_empty_preserved
    (F : ∀ α : Type, List α → List α) (hF : ParamList F) (α : Type) :
    F α [] = [] := by
  cases h : F α [] with
  | nil => rfl
  | cons y ys =>
    have hmem : y ∈ F α [] := by
      rw [h]
      exact List.Mem.head ys
    have hcontra : y ∈ ([] : List α) := free_theorem_list_subset F hF [] y hmem
    cases hcontra

/-- **Corollary — Length Invariance under Mapping**:
    The output length of `F` depends only on the shape (length) of the input list,
    never on the element values or element type. -/
theorem free_theorem_list_length_map_inv
    (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {A B : Type} (g : A → B) (xs : List A) :
    (F B (List.map g xs)).length = (F A xs).length := by
  rw [← free_theorem_list_map_comm F hF g xs]
  simp [List.length_map]

/-- **Corollary — Singleton Elements**:
    Every element of `F α [a]` must equal `a`. -/
theorem free_theorem_list_singleton_elems
    (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {α : Type} (a : α) :
    ∀ y, y ∈ F α [a] → y = a := by
  intro y hy
  have hmem : y ∈ [a] := free_theorem_list_subset F hF [a] y hy
  cases hmem with
  | head => rfl
  | tail _ hnil => cases hnil

/-- **Wadler's Binary List Operation Naturality**:
    Any parametric `F : ∀ α, List α → List α → List α` commutes with `List.map g`. -/
theorem free_theorem_list_binop_map_comm
    (F : ∀ α : Type, List α → List α → List α) (hF : ParamListBinOp F)
    {A B : Type} (g : A → B) (xs ys : List A) :
    List.map g (F A xs ys) = F B (List.map g xs) (List.map g ys) := by
  have hrel := hF (GraphRel g) xs ys (List.map g xs) (List.map g ys)
    (listRel_graphRel_map g xs) (listRel_graphRel_map g ys)
  exact ((listRel_graphRel_iff g _ _).mp hrel).symm

/-- **Wadler's Binary List Operation No-Fabrication**:
    Every element in `F α xs ys` must come from either `xs` or `ys`. -/
theorem free_theorem_list_binop_subset
    (F : ∀ α : Type, List α → List α → List α) (hF : ParamListBinOp F)
    {α : Type} (xs ys : List α) :
    ∀ z, z ∈ F α xs ys → z ∈ xs ∨ z ∈ ys := by
  let P : α → Prop := fun b => b ∈ xs ∨ b ∈ ys
  have h₁ : ListRel (RightPredRel P) xs xs :=
    listRel_rightPred_refl P xs (fun _ hx => Or.inl hx)
  have h₂ : ListRel (RightPredRel P) ys ys :=
    listRel_rightPred_refl P ys (fun _ hy => Or.inr hy)
  have hout := hF (RightPredRel P) xs ys xs ys h₁ h₂
  exact listRel_rightPred_elim hout

/-- **Wadler's Option Naturality Free Theorem**:
    Any parametric `F : ∀ α, Option α → Option α` commutes with `Option.map g`. -/
theorem free_theorem_option_map_comm
    (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F)
    {A B : Type} (g : A → B) (ox : Option A) :
    Option.map g (F A ox) = F B (Option.map g ox) := by
  have hin : OptionRel (GraphRel g) ox (Option.map g ox) :=
    (optionRel_graphRel_iff g ox (Option.map g ox)).mpr rfl
  have hout := hF (GraphRel g) ox (Option.map g ox) hin
  exact ((optionRel_graphRel_iff g _ _).mp hout).symm

/-- **Option `none` Preservation**:
    Any parametric `F : ∀ α, Option α → Option α` MUST map `none` to `none`. -/
theorem free_theorem_option_none_preserved
    (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F) (α : Type) :
    F α none = none := by
  have hout : OptionRel (RightPredRel (fun _ : α => False)) (F α none) (F α none) :=
    hF (RightPredRel (fun _ : α => False)) none none OptionRel.none
  cases h : F α none with
  | none => rfl
  | some a =>
    rw [h] at hout
    cases hout with
    | some hfalse => exact False.elim hfalse

/-- **Option No-Fabrication**:
    Any parametric `F : ∀ α, Option α → Option α` on `some x` can only return `none` or `some x`. -/
theorem free_theorem_option_subset
    (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F) {α : Type} (x : α) :
    F α (some x) = none ∨ F α (some x) = some x := by
  have hout : OptionRel (RightPredRel (fun b : α => b = x)) (F α (some x)) (F α (some x)) :=
    hF (RightPredRel (fun b : α => b = x)) (some x) (some x) (OptionRel.some rfl)
  cases h : F α (some x) with
  | none => exact Or.inl rfl
  | some y =>
    rw [h] at hout
    cases hout with
    | some hy =>
      cases hy
      exact Or.inr rfl

/-- **Wadler's `foldr` / Church-List Fusion Free Theorem**:
    If `h : B₁ → B₂` is a fold-homomorphism (`h n₁ = n₂` and `∀ a b, h (c₁ a b) = c₂ a (h b)`),
    then `h (C B₁ c₁ n₁) = C B₂ c₂ n₂` for any parametric Church list `C`. -/
theorem free_theorem_church_list_fusion
    {α B₁ B₂ : Type}
    (C : ∀ β : Type, (α → β → β) → β → β) (hC : ParamChurchList C)
    (h : B₁ → B₂) (c₁ : α → B₁ → B₁) (c₂ : α → B₂ → B₂) (n₁ : B₁) (n₂ : B₂)
    (h_nil : h n₁ = n₂)
    (h_cons : ∀ a b, h (c₁ a b) = c₂ a (h b)) :
    h (C B₁ c₁ n₁) = C B₂ c₂ n₂ := by
  have hrel := hC (GraphRel h) c₁ c₂ n₁ n₂
    (fun a b₁ b₂ hb => by
      change c₂ a b₂ = h (c₁ a b₁)
      rw [hb, h_cons])
    h_nil.symm
  exact hrel.symm

/-- **Reynolds Representation Independence (Zero-Escape Abstraction Theorem)**:
    If two internal representations `S₁` and `S₂` of an abstract module are related
    by a simulation relation `R` (preserving `init`, `step`, and observable projection `obs`),
    then NO parametric client can distinguish `S₁` from `S₂` — guaranteeing zero-escape
    encapsulation for Gift's opaque generic abstractions. -/
theorem representation_independence_zero_escape
    {O S₁ S₂ : Type}
    (Client : ∀ S : Type, S → (S → S) → (S → O) → O)
    (hClient : ParamAbstractClient O Client)
    (R : Rel S₁ S₂)
    (init₁ : S₁) (init₂ : S₂)
    (step₁ : S₁ → S₁) (step₂ : S₂ → S₂)
    (obs₁ : S₁ → O) (obs₂ : S₂ → O)
    (h_init : R init₁ init₂)
    (h_step : ∀ s₁ s₂, R s₁ s₂ → R (step₁ s₁) (step₂ s₂))
    (h_obs : ∀ s₁ s₂, R s₁ s₂ → obs₁ s₁ = obs₂ s₂) :
    Client S₁ init₁ step₁ obs₁ = Client S₂ init₂ step₂ obs₂ :=
  hClient R init₁ init₂ step₁ step₂ obs₁ obs₂ h_init h_step h_obs

/-!
## 5. Non-Vacuity Witnesses (Concrete Parametric Functions)
-/

/-- The polymorphic identity function satisfies `ParamId`. -/
theorem witness_param_id : ParamId (fun _ x => x) :=
  fun _ _ _ h => h

/-- The polymorphic first projection satisfies `ParamConst`. -/
theorem witness_param_fst : ParamConst (fun _ x _ => x) :=
  fun _ _ _ _ _ h₁ _ => h₁

/-- The polymorphic second projection satisfies `ParamConst`. -/
theorem witness_param_snd : ParamConst (fun _ _ y => y) :=
  fun _ _ _ _ _ _ h₂ => h₂

/-- `List.reverse` satisfies `ParamList` (hence automatically enjoys map-commutation
    and element-subset via Wadler's free theorems!). -/
theorem witness_param_reverse : ParamList (fun _ xs => xs.reverse) :=
  fun _ _ _ h => listRel_reverse h

/-- `List.append` satisfies `ParamListBinOp`. -/
theorem witness_param_append : ParamListBinOp (fun _ xs ys => xs ++ ys) :=
  fun _ _ _ _ _ h₁ h₂ => listRel_append h₁ h₂

/-- Concrete instantiation: `List.map g xs.reverse = (List.map g xs).reverse`
    derived purely as a free theorem from `witness_param_reverse`! -/
theorem reverse_map_comm_free {A B : Type} (g : A → B) (xs : List A) :
    List.map g xs.reverse = (List.map g xs).reverse :=
  free_theorem_list_map_comm (fun _ l => l.reverse) witness_param_reverse g xs

/-- Concrete instantiation: every element of `xs.reverse` is in `xs`,
    derived purely as a free theorem from `witness_param_reverse`! -/
theorem reverse_subset_free {α : Type} (xs : List α) :
    ∀ y, y ∈ xs.reverse → y ∈ xs :=
  free_theorem_list_subset (fun _ l => l.reverse) witness_param_reverse xs

end Gift.Parametricity

/-!
## 6. Machine-Checked Axiom Audit
-/

#print axioms Gift.Parametricity.free_theorem_id
#print axioms Gift.Parametricity.free_theorem_bool_choice
#print axioms Gift.Parametricity.free_theorem_bool_uniform
#print axioms Gift.Parametricity.free_theorem_list_map_comm
#print axioms Gift.Parametricity.free_theorem_list_subset
#print axioms Gift.Parametricity.free_theorem_list_pred_preserved
#print axioms Gift.Parametricity.free_theorem_list_empty_preserved
#print axioms Gift.Parametricity.free_theorem_list_length_map_inv
#print axioms Gift.Parametricity.free_theorem_list_singleton_elems
#print axioms Gift.Parametricity.free_theorem_list_binop_map_comm
#print axioms Gift.Parametricity.free_theorem_list_binop_subset
#print axioms Gift.Parametricity.free_theorem_option_map_comm
#print axioms Gift.Parametricity.free_theorem_option_none_preserved
#print axioms Gift.Parametricity.free_theorem_option_subset
#print axioms Gift.Parametricity.free_theorem_church_list_fusion
#print axioms Gift.Parametricity.representation_independence_zero_escape
#print axioms Gift.Parametricity.reverse_map_comm_free
#print axioms Gift.Parametricity.reverse_subset_free
