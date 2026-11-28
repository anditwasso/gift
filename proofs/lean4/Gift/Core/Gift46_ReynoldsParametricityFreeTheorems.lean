-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-! Gift46: Reynolds Relational Parametricity & Wadler's Free Theorems. -/

namespace Gift.Parametricity

/-! ## 1. Core Binary Relations & Functorial Liftings -/

abbrev Rel (A B : Type) : Type := A → B → Prop
def GraphRel {A B : Type} (f : A → B) : Rel A B := fun a b => b = f a
def RightPredRel {A B : Type} (P : B → Prop) : Rel A B := fun _ b => P b

inductive ListRel {A B : Type} (R : Rel A B) : List A → List B → Prop where
  | nil : ListRel R [] []
  | cons {a b xs ys} : R a b → ListRel R xs ys → ListRel R (a :: xs) (b :: ys)

inductive OptionRel {A B : Type} (R : Rel A B) : Option A → Option B → Prop where
  | none : OptionRel R none none
  | some {a b} : R a b → OptionRel R (some a) (some b)

theorem listRel_graphRel_iff {A B : Type} (g : A → B) (xs : List A) (ys : List B) :
    ListRel (GraphRel g) xs ys ↔ ys = List.map g xs := by
  constructor
  · intro h; induction h with | nil => rfl | cons hab _ ih => cases hab; cases ih; rfl
  · intro h; cases h; induction xs with | nil => exact .nil | cons _ _ ih => exact .cons rfl ih

theorem listRel_graphRel_map {A B : Type} (g : A → B) (xs : List A) :
    ListRel (GraphRel g) xs (List.map g xs) :=
  (listRel_graphRel_iff g xs (List.map g xs)).mpr rfl

theorem listRel_reverseAux {A B : Type} {R : Rel A B}
    {xs accX : List A} {ys accY : List B}
    (h : ListRel R xs ys) (hacc : ListRel R accX accY) :
    ListRel R (List.reverseAux xs accX) (List.reverseAux ys accY) := by
  induction h generalizing accX accY with
  | nil => exact hacc
  | cons hab _ ih => exact ih (.cons hab hacc)

theorem listRel_reverse {A B : Type} {R : Rel A B} {xs : List A} {ys : List B}
    (h : ListRel R xs ys) : ListRel R xs.reverse ys.reverse :=
  listRel_reverseAux h .nil

theorem listRel_rightPred_refl {A : Type} (P : A → Prop) (xs : List A)
    (h : ∀ x, x ∈ xs → P x) : ListRel (RightPredRel P) xs xs := by
  induction xs with
  | nil => exact .nil
  | cons a as ih => exact .cons (h a (List.Mem.head as)) (ih fun x hx => h x (List.Mem.tail a hx))

theorem listRel_rightPred_elim {A B : Type} {P : B → Prop} {xs : List A} {ys : List B}
    (h : ListRel (RightPredRel P) xs ys) : ∀ y, y ∈ ys → P y := by
  induction h with
  | nil => intro _ hy; cases hy
  | cons hab _ ih => intro y hy; cases hy with | head => exact hab | tail _ hmem => exact ih y hmem

theorem optionRel_graphRel_iff {A B : Type} (g : A → B) (ox : Option A) (oy : Option B) :
    OptionRel (GraphRel g) ox oy ↔ oy = Option.map g ox := by
  constructor
  · intro h; cases h with | none => rfl | some hab => cases hab; rfl
  · intro h; cases h; cases ox with | none => exact .none | some _ => exact .some rfl

/-! ## 2. Reynolds Relational Parametricity Predicates -/

def ParamId (F : ∀ α : Type, α → α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (a : A) (b : B), R a b → R (F A a) (F B b)

def ParamConst (F : ∀ α : Type, α → α → α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (a₁ : A) (b₁ : B) (a₂ : A) (b₂ : B),
    R a₁ b₁ → R a₂ b₂ → R (F A a₁ a₂) (F B b₁ b₂)

def ParamList (F : ∀ α : Type, List α → List α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (xs : List A) (ys : List B),
    ListRel R xs ys → ListRel R (F A xs) (F B ys)

def ParamListBinOp (F : ∀ α : Type, List α → List α → List α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (xs₁ xs₂ : List A) (ys₁ ys₂ : List B),
    ListRel R xs₁ ys₁ → ListRel R xs₂ ys₂ → ListRel R (F A xs₁ xs₂) (F B ys₁ ys₂)

def ParamOption (F : ∀ α : Type, Option α → Option α) : Prop :=
  ∀ {A B : Type} (R : Rel A B) (ox : Option A) (oy : Option B),
    OptionRel R ox oy → OptionRel R (F A ox) (F B oy)

def ParamChurchList {α : Type} (C : ∀ β : Type, (α → β → β) → β → β) : Prop :=
  ∀ {B₁ B₂ : Type} (R : Rel B₁ B₂)
    (c₁ : α → B₁ → B₁) (c₂ : α → B₂ → B₂) (n₁ : B₁) (n₂ : B₂),
    (∀ a b₁ b₂, R b₁ b₂ → R (c₁ a b₁) (c₂ a b₂)) → R n₁ n₂ → R (C B₁ c₁ n₁) (C B₂ c₂ n₂)

def ParamAbstractClient (O : Type)
    (Client : ∀ S : Type, S → (S → S) → (S → O) → O) : Prop :=
  ∀ {S₁ S₂ : Type} (R : Rel S₁ S₂)
    (init₁ : S₁) (init₂ : S₂) (step₁ : S₁ → S₁) (step₂ : S₂ → S₂)
    (obs₁ : S₁ → O) (obs₂ : S₂ → O),
    R init₁ init₂ →
    (∀ s₁ s₂, R s₁ s₂ → R (step₁ s₁) (step₂ s₂)) →
    (∀ s₁ s₂, R s₁ s₂ → obs₁ s₁ = obs₂ s₂) →
    Client S₁ init₁ step₁ obs₁ = Client S₂ init₂ step₂ obs₂

/-! ## 3. Wadler's Free Theorems & Reynolds Abstraction -/

/-- Identity Free Theorem: any parametric `∀ α, α → α` is the identity. -/
theorem free_theorem_id (F : ∀ α : Type, α → α) (hF : ParamId F) :
    ∀ (α : Type) (x : α), F α x = x :=
  fun α x => hF (RightPredRel (fun b : α => b = x)) x x rfl

/-- Church Boolean Uniformity: any parametric `∀ α, α → α → α` is globally `fst` or `snd`. -/
theorem free_theorem_bool_uniform (F : ∀ α : Type, α → α → α) (hF : ParamConst F) :
    (∀ (α : Type) (x y : α), F α x y = x) ∨ (∀ (α : Type) (x y : α), F α x y = y) := by
  cases hbool : F Bool true false with
  | true =>
    left; intro α x y
    have hrel := hF (GraphRel (fun b : Bool => if b then x else y)) true x false y rfl rfl
    change F α x y = (if F Bool true false then x else y) at hrel
    rw [hbool] at hrel; exact hrel
  | false =>
    right; intro α x y
    have hrel := hF (GraphRel (fun b : Bool => if b then x else y)) true x false y rfl rfl
    change F α x y = (if F Bool true false then x else y) at hrel
    rw [hbool] at hrel; exact hrel

/-- List Naturality: parametric `∀ α, List α → List α` commutes with `List.map`. -/
theorem free_theorem_list_map_comm (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {A B : Type} (g : A → B) (xs : List A) :
    List.map g (F A xs) = F B (List.map g xs) :=
  ((listRel_graphRel_iff g _ _).mp (hF (GraphRel g) xs _ (listRel_graphRel_map g xs))).symm

/-- List No-Fabrication: every element of `F α xs` already appears in `xs`. -/
theorem free_theorem_list_subset (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {α : Type} (xs : List α) : ∀ y, y ∈ F α xs → y ∈ xs :=
  listRel_rightPred_elim (hF (RightPredRel (fun b : α => b ∈ xs)) xs xs
    (listRel_rightPred_refl _ xs fun _ hx => hx))

/-- Empty list preservation: any parametric `∀ α, List α → List α` maps `[]` to `[]`. -/
theorem free_theorem_list_empty_preserved (F : ∀ α : Type, List α → List α) (hF : ParamList F) (α : Type) :
    F α [] = [] := by
  cases h : F α [] with
  | nil => rfl
  | cons y ys =>
    have hcontra : y ∈ ([] : List α) :=
      free_theorem_list_subset F hF [] y (h ▸ List.Mem.head ys)
    cases hcontra

/-- Length invariance under `List.map`. -/
theorem free_theorem_list_length_map_inv (F : ∀ α : Type, List α → List α) (hF : ParamList F)
    {A B : Type} (g : A → B) (xs : List A) :
    (F B (List.map g xs)).length = (F A xs).length := by
  rw [← free_theorem_list_map_comm F hF g xs]; simp [List.length_map]

/-- Binary list operation naturality. -/
theorem free_theorem_list_binop_map_comm (F : ∀ α : Type, List α → List α → List α) (hF : ParamListBinOp F)
    {A B : Type} (g : A → B) (xs ys : List A) :
    List.map g (F A xs ys) = F B (List.map g xs) (List.map g ys) :=
  ((listRel_graphRel_iff g _ _).mp
    (hF (GraphRel g) xs ys _ _ (listRel_graphRel_map g xs) (listRel_graphRel_map g ys))).symm

/-- Binary list operation no-fabrication. -/
theorem free_theorem_list_binop_subset (F : ∀ α : Type, List α → List α → List α) (hF : ParamListBinOp F)
    {α : Type} (xs ys : List α) : ∀ z, z ∈ F α xs ys → z ∈ xs ∨ z ∈ ys :=
  listRel_rightPred_elim (hF (RightPredRel fun b : α => b ∈ xs ∨ b ∈ ys) xs ys xs ys
    (listRel_rightPred_refl _ xs fun _ hx => .inl hx)
    (listRel_rightPred_refl _ ys fun _ hy => .inr hy))

/-- Option naturality. -/
theorem free_theorem_option_map_comm (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F)
    {A B : Type} (g : A → B) (ox : Option A) :
    Option.map g (F A ox) = F B (Option.map g ox) :=
  ((optionRel_graphRel_iff g _ _).mp
    (hF (GraphRel g) ox _ ((optionRel_graphRel_iff g ox _).mpr rfl))).symm

/-- Option `none` preservation. -/
theorem free_theorem_option_none_preserved (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F) (α : Type) :
    F α none = none := by
  have hout : OptionRel (RightPredRel (fun _ : α => False)) (F α none) (F α none) :=
    hF (RightPredRel (fun _ : α => False)) none none .none
  cases h : F α none with
  | none => rfl
  | some _ => rw [h] at hout; cases hout with | some hf => exact False.elim hf

/-- Option no-fabrication. -/
theorem free_theorem_option_subset (F : ∀ α : Type, Option α → Option α) (hF : ParamOption F)
    {α : Type} (x : α) : F α (some x) = none ∨ F α (some x) = some x := by
  have hout := hF (RightPredRel (fun b : α => b = x)) (some x) (some x) (.some rfl)
  cases h : F α (some x) with
  | none => exact .inl rfl
  | some _ => rw [h] at hout; cases hout with | some hy => cases hy; exact .inr rfl

/-- Wadler's `foldr` / Church-List Fusion Free Theorem. -/
theorem free_theorem_church_list_fusion {α B₁ B₂ : Type}
    (C : ∀ β : Type, (α → β → β) → β → β) (hC : ParamChurchList C)
    (h : B₁ → B₂) (c₁ : α → B₁ → B₁) (c₂ : α → B₂ → B₂) (n₁ : B₁) (n₂ : B₂)
    (h_nil : h n₁ = n₂) (h_cons : ∀ a b, h (c₁ a b) = c₂ a (h b)) :
    h (C B₁ c₁ n₁) = C B₂ c₂ n₂ :=
  (hC (GraphRel h) c₁ c₂ n₁ n₂ (fun a b₁ b₂ hb => by change c₂ a b₂ = h (c₁ a b₁); rw [hb, h_cons]) h_nil.symm).symm

/-- Reynolds Representation Independence (Zero-Escape Abstraction Theorem). -/
theorem representation_independence_zero_escape {O S₁ S₂ : Type}
    (Client : ∀ S : Type, S → (S → S) → (S → O) → O) (hClient : ParamAbstractClient O Client)
    (R : Rel S₁ S₂) (init₁ : S₁) (init₂ : S₂) (step₁ : S₁ → S₁) (step₂ : S₂ → S₂)
    (obs₁ : S₁ → O) (obs₂ : S₂ → O) (h_init : R init₁ init₂)
    (h_step : ∀ s₁ s₂, R s₁ s₂ → R (step₁ s₁) (step₂ s₂))
    (h_obs : ∀ s₁ s₂, R s₁ s₂ → obs₁ s₁ = obs₂ s₂) :
    Client S₁ init₁ step₁ obs₁ = Client S₂ init₂ step₂ obs₂ :=
  hClient R init₁ init₂ step₁ step₂ obs₁ obs₂ h_init h_step h_obs

/-- Non-vacuity witness: `List.reverse` is parametric, yielding `List.map g xs.reverse = (List.map g xs).reverse`. -/
theorem witness_param_reverse : ParamList (fun _ xs => xs.reverse) := fun _ _ _ h => listRel_reverse h

theorem reverse_map_comm_free {A B : Type} (g : A → B) (xs : List A) :
    List.map g xs.reverse = (List.map g xs).reverse :=
  free_theorem_list_map_comm (fun _ l => l.reverse) witness_param_reverse g xs

end Gift.Parametricity
