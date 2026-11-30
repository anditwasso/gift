/-
  Gift Invention 3 — Code-as-Certified-MBSE
  Proof Tier: L1 (Abstract Galois Reflection & Multi-Viewpoint Soundness)
  Zero sorry, zero custom axioms, autoImplicit = false.
-/
set_option autoImplicit false

namespace Gift.MBSE.Galois

universe u v w

class Poset (α : Type u) where
  le : α → α → Prop
  le_refl : ∀ x, le x x
  le_trans : ∀ {x y z}, le x y → le y z → le x z

infix:50 " ⊑ " => Poset.le

structure GaloisConnection (C : Type u) (A : Type v) [Poset C] [Poset A] where
  alpha : C → A
  gamma : A → C
  adj   : ∀ (c : C) (a : A), alpha c ⊑ a ↔ c ⊑ gamma a

namespace GaloisConnection

variable {C : Type u} {A : Type v} [Poset C] [Poset A]

theorem extensive (gc : GaloisConnection C A) (c : C) :
    c ⊑ gc.gamma (gc.alpha c) :=
  (gc.adj c (gc.alpha c)).mp (Poset.le_refl (gc.alpha c))

theorem alpha_mono (gc : GaloisConnection C A) {c₁ c₂ : C} (h : c₁ ⊑ c₂) :
    gc.alpha c₁ ⊑ gc.alpha c₂ :=
  (gc.adj c₁ (gc.alpha c₂)).mpr (Poset.le_trans h (gc.extensive c₂))

theorem safety_reflection (gc : GaloisConnection C A)
    (c : C) (safeView : A) (hView : gc.alpha c ⊑ safeView) :
    c ⊑ gc.gamma safeView :=
  (gc.adj c safeView).mp hView

theorem forward_safety_preservation (gc : GaloisConnection C A)
    (c safeConc : C) (hConc : c ⊑ safeConc) :
    gc.alpha c ⊑ gc.alpha safeConc :=
  gc.alpha_mono hConc

end GaloisConnection

instance (Trace : Type u) : Poset (Trace → Prop) where
  le P Q := ∀ t, P t → Q t
  le_refl _ _ h := h
  le_trans h₁ h₂ t ht := h₂ t (h₁ t ht)

theorem multi_view_safety_reflection
    {Trace : Type u} {Idx : Type w}
    (Views : Idx → Type v) [∀ i, Poset (Views i)]
    (gc : ∀ i, GaloisConnection (Trace → Prop) (Views i))
    (sys : Trace → Prop)
    (safeView : ∀ i, Views i)
    (hAll : ∀ i, (gc i).alpha sys ⊑ safeView i) :
    ∀ t, sys t → ∀ i, (gc i).gamma (safeView i) t := by
  intro t ht i
  exact (gc i).safety_reflection sys (safeView i) (hAll i) t ht

end Gift.MBSE.Galois
