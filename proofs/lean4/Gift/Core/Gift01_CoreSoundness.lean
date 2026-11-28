-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2) @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-!
# Gift Core Calculus (λ_Gift) — Small-Step Semantics, Typing, and Soundness

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, no Mathlib)
covering Gift's Core λ_Gift calculus (Gift Docs 91–93):
- Types `Ty` with effect rows `EffRow := List Nat` on function types
- De Bruijn expressions `Expr` with values, pairs, sums, `Never` eliminator (`absurd`),
  and algebraic/checked effect failure & handling (`fail` / `catch`)
- Call-by-value small-step operational semantics `Step`
- Typing judgment `HasType` with effect row subsumption `EffSub`
- Full machine-checked metatheory:
  1. `val_irreducible` & `fail_irreducible`
  2. `step_deterministic`
  3. `never_uninhabited`
  4. `canonical_forms_bool`, `canonical_forms_fn`, `canonical_forms_pair`, `canonical_forms_sum`
  5. `renaming_preservation`, `weakening`, `subst_preservation`, `subst0_preservation`
  6. `preservation` (Subject Reduction)
  7. `progress`
  8. `multi_step_soundness` (Type Safety) and `pure_never_fails` (Effect Soundness)
-/

namespace GiftCore

/-! ## 1. Effect Rows and Types -/

/-- Effect row represented as a list of effect identifiers. -/
abbrev EffRow := List Nat

/-- Effect row subsumption: every effect in `E₁` is permitted in `E₂`. -/
def EffSub (E₁ E₂ : EffRow) : Prop :=
  ∀ e, e ∈ E₁ → e ∈ E₂

theorem EffSub.refl (E : EffRow) : EffSub E E :=
  fun _ h => h

theorem EffSub.trans {E₁ E₂ E₃ : EffRow} (h₁ : EffSub E₁ E₂) (h₂ : EffSub E₂ E₃) :
    EffSub E₁ E₃ :=
  fun e he => h₂ e (h₁ e he)

theorem EffSub.nil (E : EffRow) : EffSub [] E :=
  fun _ h => nomatch h

/-- Core λ_Gift types. -/
inductive Ty : Type where
  | unit  : Ty
  | bool  : Ty
  | int   : Ty
  | never : Ty
  | fn    : Ty → Ty → EffRow → Ty
  | pair  : Ty → Ty → Ty
  | sum   : Ty → Ty → Ty
  deriving DecidableEq, Repr

/-- Typing context mapping de Bruijn indices to types. -/
abbrev Ctx := List Ty

/-! ## 2. Expressions and Values -/

/-- Core λ_Gift expressions using de Bruijn indices. -/
inductive Expr : Type where
  | vUnit  : Expr
  | vBool  : Bool → Expr
  | vInt   : Int → Expr
  | vLam   : Ty → Expr → Expr
  | vPair  : Expr → Expr → Expr
  | vInl   : Expr → Expr
  | vInr   : Expr → Expr
  | var    : Nat → Expr
  | app    : Expr → Expr → Expr
  | letIn  : Expr → Expr → Expr
  | ifElse : Expr → Expr → Expr → Expr
  | mkPair : Expr → Expr → Expr
  | fst    : Expr → Expr
  | snd    : Expr → Expr
  | inl    : Expr → Expr
  | inr    : Expr → Expr
  | caseOf : Expr → Expr → Expr → Expr
  | absurd : Expr → Expr
  | fail   : Nat → Expr
  | catch  : Nat → Expr → Expr → Expr
  deriving DecidableEq, Repr

/-- Value predicate for Core λ_Gift. -/
inductive IsValue : Expr → Prop where
  | vUnit : IsValue .vUnit
  | vBool {b : Bool} : IsValue (.vBool b)
  | vInt  {n : Int} : IsValue (.vInt n)
  | vLam  {A : Ty} {body : Expr} : IsValue (.vLam A body)
  | vPair {v₁ v₂ : Expr} : IsValue v₁ → IsValue v₂ → IsValue (.vPair v₁ v₂)
  | vInl  {v : Expr} : IsValue v → IsValue (.vInl v)
  | vInr  {v : Expr} : IsValue v → IsValue (.vInr v)

/-! ## 3. De Bruijn Renaming and Substitution -/

/-- Lift a variable renaming under one binder. -/
def liftRen (ρ : Nat → Nat) : Nat → Nat
  | 0     => 0
  | n + 1 => ρ n + 1

/-- Apply a variable renaming to an expression. -/
def rename (ρ : Nat → Nat) : Expr → Expr
  | .vUnit        => .vUnit
  | .vBool b      => .vBool b
  | .vInt n       => .vInt n
  | .vLam A body  => .vLam A (rename (liftRen ρ) body)
  | .vPair e₁ e₂  => .vPair (rename ρ e₁) (rename ρ e₂)
  | .vInl e       => .vInl (rename ρ e)
  | .vInr e       => .vInr (rename ρ e)
  | .var i        => .var (ρ i)
  | .app e₁ e₂    => .app (rename ρ e₁) (rename ρ e₂)
  | .letIn e₁ e₂  => .letIn (rename ρ e₁) (rename (liftRen ρ) e₂)
  | .ifElse c t f => .ifElse (rename ρ c) (rename ρ t) (rename ρ f)
  | .mkPair e₁ e₂ => .mkPair (rename ρ e₁) (rename ρ e₂)
  | .fst e        => .fst (rename ρ e)
  | .snd e        => .snd (rename ρ e)
  | .inl e        => .inl (rename ρ e)
  | .inr e        => .inr (rename ρ e)
  | .caseOf s l r => .caseOf (rename ρ s) (rename (liftRen ρ) l) (rename (liftRen ρ) r)
  | .absurd e     => .absurd (rename ρ e)
  | .fail k       => .fail k
  | .catch k b h  => .catch k (rename ρ b) (rename ρ h)

/-- Lift a parallel substitution under one binder. -/
def liftSub (σ : Nat → Expr) : Nat → Expr
  | 0     => .var 0
  | n + 1 => rename (· + 1) (σ n)

/-- Apply a parallel substitution to an expression. -/
def subst (σ : Nat → Expr) : Expr → Expr
  | .vUnit        => .vUnit
  | .vBool b      => .vBool b
  | .vInt n       => .vInt n
  | .vLam A body  => .vLam A (subst (liftSub σ) body)
  | .vPair e₁ e₂  => .vPair (subst σ e₁) (subst σ e₂)
  | .vInl e       => .vInl (subst σ e)
  | .vInr e       => .vInr (subst σ e)
  | .var i        => σ i
  | .app e₁ e₂    => .app (subst σ e₁) (subst σ e₂)
  | .letIn e₁ e₂  => .letIn (subst σ e₁) (subst (liftSub σ) e₂)
  | .ifElse c t f => .ifElse (subst σ c) (subst σ t) (subst σ f)
  | .mkPair e₁ e₂ => .mkPair (subst σ e₁) (subst σ e₂)
  | .fst e        => .fst (subst σ e)
  | .snd e        => .snd (subst σ e)
  | .inl e        => .inl (subst σ e)
  | .inr e        => .inr (subst σ e)
  | .caseOf s l r => .caseOf (subst σ s) (subst (liftSub σ) l) (subst (liftSub σ) r)
  | .absurd e     => .absurd (subst σ e)
  | .fail k       => .fail k
  | .catch k b h  => .catch k (subst σ b) (subst σ h)

/-- Single-variable substitution map replacing index `0` with `s` and shifting down. -/
def sub0 (s : Expr) : Nat → Expr
  | 0     => s
  | n + 1 => .var n

/-- Substitute `s` for de Bruijn index `0` in `e`. -/
def subst0 (s : Expr) (e : Expr) : Expr :=
  subst (sub0 s) e

theorem rename_isValue {ρ : Nat → Nat} {v : Expr} (hv : IsValue v) :
    IsValue (rename ρ v) := by
  induction hv with
  | vUnit => exact .vUnit
  | vBool => exact .vBool
  | vInt  => exact .vInt
  | vLam  => exact .vLam
  | vPair _ _ ih₁ ih₂ => exact .vPair ih₁ ih₂
  | vInl _ ih => exact .vInl ih
  | vInr _ ih => exact .vInr ih

theorem subst_isValue {σ : Nat → Expr} {v : Expr} (hv : IsValue v) :
    IsValue (subst σ v) := by
  induction hv with
  | vUnit => exact .vUnit
  | vBool => exact .vBool
  | vInt  => exact .vInt
  | vLam  => exact .vLam
  | vPair _ _ ih₁ ih₂ => exact .vPair ih₁ ih₂
  | vInl _ ih => exact .vInl ih
  | vInr _ ih => exact .vInr ih

/-! ## 4. Call-by-Value Small-Step Operational Semantics -/

/-- Call-by-value small-step reduction relation `e ⟶ e'`. -/
inductive Step : Expr → Expr → Prop where
  | appL          {e₁ e₁' e₂ : Expr} : Step e₁ e₁' → Step (.app e₁ e₂) (.app e₁' e₂)
  | appR          {v₁ e₂ e₂' : Expr} : IsValue v₁ → Step e₂ e₂' → Step (.app v₁ e₂) (.app v₁ e₂')
  | appBeta       {A : Ty} {body v₂ : Expr} : IsValue v₂ → Step (.app (.vLam A body) v₂) (subst0 v₂ body)
  | appFailL      {k : Nat} {e₂ : Expr} : Step (.app (.fail k) e₂) (.fail k)
  | appFailR      {v₁ : Expr} {k : Nat} : IsValue v₁ → Step (.app v₁ (.fail k)) (.fail k)
  | letStep       {e₁ e₁' e₂ : Expr} : Step e₁ e₁' → Step (.letIn e₁ e₂) (.letIn e₁' e₂)
  | letBeta       {v₁ e₂ : Expr} : IsValue v₁ → Step (.letIn v₁ e₂) (subst0 v₁ e₂)
  | letFail       {k : Nat} {e₂ : Expr} : Step (.letIn (.fail k) e₂) (.fail k)
  | ifStep        {c c' t f : Expr} : Step c c' → Step (.ifElse c t f) (.ifElse c' t f)
  | ifTrue        {t f : Expr} : Step (.ifElse (.vBool true) t f) t
  | ifFalse       {t f : Expr} : Step (.ifElse (.vBool false) t f) f
  | ifFail        {k : Nat} {t f : Expr} : Step (.ifElse (.fail k) t f) (.fail k)
  | mkPairL       {e₁ e₁' e₂ : Expr} : Step e₁ e₁' → Step (.mkPair e₁ e₂) (.mkPair e₁' e₂)
  | mkPairR       {v₁ e₂ e₂' : Expr} : IsValue v₁ → Step e₂ e₂' → Step (.mkPair v₁ e₂) (.mkPair v₁ e₂')
  | mkPairVal     {v₁ v₂ : Expr} : IsValue v₁ → IsValue v₂ → Step (.mkPair v₁ v₂) (.vPair v₁ v₂)
  | mkPairFailL   {k : Nat} {e₂ : Expr} : Step (.mkPair (.fail k) e₂) (.fail k)
  | mkPairFailR   {v₁ : Expr} {k : Nat} : IsValue v₁ → Step (.mkPair v₁ (.fail k)) (.fail k)
  | fstStep       {e e' : Expr} : Step e e' → Step (.fst e) (.fst e')
  | fstVal        {v₁ v₂ : Expr} : IsValue v₁ → IsValue v₂ → Step (.fst (.vPair v₁ v₂)) v₁
  | fstFail       {k : Nat} : Step (.fst (.fail k)) (.fail k)
  | sndStep       {e e' : Expr} : Step e e' → Step (.snd e) (.snd e')
  | sndVal        {v₁ v₂ : Expr} : IsValue v₁ → IsValue v₂ → Step (.snd (.vPair v₁ v₂)) v₂
  | sndFail       {k : Nat} : Step (.snd (.fail k)) (.fail k)
  | inlStep       {e e' : Expr} : Step e e' → Step (.inl e) (.inl e')
  | inlVal        {v : Expr} : IsValue v → Step (.inl v) (.vInl v)
  | inlFail       {k : Nat} : Step (.inl (.fail k)) (.fail k)
  | inrStep       {e e' : Expr} : Step e e' → Step (.inr e) (.inr e')
  | inrVal        {v : Expr} : IsValue v → Step (.inr v) (.vInr v)
  | inrFail       {k : Nat} : Step (.inr (.fail k)) (.fail k)
  | caseStep      {s s' l r : Expr} : Step s s' → Step (.caseOf s l r) (.caseOf s' l r)
  | caseInl       {v l r : Expr} : IsValue v → Step (.caseOf (.vInl v) l r) (subst0 v l)
  | caseInr       {v l r : Expr} : IsValue v → Step (.caseOf (.vInr v) l r) (subst0 v r)
  | caseFail      {k : Nat} {l r : Expr} : Step (.caseOf (.fail k) l r) (.fail k)
  | absurdStep    {e e' : Expr} : Step e e' → Step (.absurd e) (.absurd e')
  | absurdFail    {k : Nat} : Step (.absurd (.fail k)) (.fail k)
  | catchStep     {k : Nat} {b b' h : Expr} : Step b b' → Step (.catch k b h) (.catch k b' h)
  | catchVal      {k : Nat} {v h : Expr} : IsValue v → Step (.catch k v h) v
  | catchFailHit  {k : Nat} {h : Expr} : Step (.catch k (.fail k) h) h
  | catchFailMiss {k k' : Nat} {h : Expr} : k' ≠ k → Step (.catch k (.fail k') h) (.fail k')

/-- Reflexive-transitive closure of `Step`. -/
inductive MultiStep : Expr → Expr → Prop where
  | refl {e : Expr} : MultiStep e e
  | step {e e₁ e₂ : Expr} : Step e e₁ → MultiStep e₁ e₂ → MultiStep e e₂

/-! ## 5. Irreducibility and Determinism -/

/-- Values do not step. -/
theorem val_irreducible {v e' : Expr} (hv : IsValue v) (hs : Step v e') : False := by
  cases hv <;> cases hs

/-- Failure terms do not step. -/
theorem fail_irreducible {k : Nat} {e' : Expr} (hs : Step (.fail k) e') : False := by
  cases hs

/-- Small-step reduction is deterministic. -/
theorem step_deterministic {e e₁ e₂ : Expr} (h₁ : Step e e₁) (h₂ : Step e e₂) :
    e₁ = e₂ := by
  induction h₁ generalizing e₂ with
  | appL hs₁ ih =>
    cases h₂ with
    | appL hs₂       => rw [ih hs₂]
    | appR hv₁ _     => exact False.elim (val_irreducible hv₁ hs₁)
    | appBeta _      => exact False.elim (val_irreducible .vLam hs₁)
    | appFailL       => exact False.elim (fail_irreducible hs₁)
    | appFailR hv₁   => exact False.elim (val_irreducible hv₁ hs₁)
  | appR hv₁ hs₁ ih =>
    cases h₂ with
    | appL hs₂       => exact False.elim (val_irreducible hv₁ hs₂)
    | appR _ hs₂     => rw [ih hs₂]
    | appBeta hv₂    => exact False.elim (val_irreducible hv₂ hs₁)
    | appFailL       => cases hv₁
    | appFailR _     => exact False.elim (fail_irreducible hs₁)
  | appBeta hv₂ =>
    cases h₂ with
    | appL hs₂       => exact False.elim (val_irreducible .vLam hs₂)
    | appR _ hs₂     => exact False.elim (val_irreducible hv₂ hs₂)
    | appBeta _      => rfl
    | appFailR _     => cases hv₂
  | appFailL =>
    cases h₂ with
    | appL hs₂       => exact False.elim (fail_irreducible hs₂)
    | appR hv₁ _     => cases hv₁
    | appFailL       => rfl
    | appFailR hv₁   => cases hv₁
  | appFailR hv₁ =>
    cases h₂ with
    | appL hs₂       => exact False.elim (val_irreducible hv₁ hs₂)
    | appR _ hs₂     => exact False.elim (fail_irreducible hs₂)
    | appBeta hv₂    => cases hv₂
    | appFailL       => cases hv₁
    | appFailR _     => rfl
  | letStep hs₁ ih =>
    cases h₂ with
    | letStep hs₂    => rw [ih hs₂]
    | letBeta hv₁    => exact False.elim (val_irreducible hv₁ hs₁)
    | letFail        => exact False.elim (fail_irreducible hs₁)
  | letBeta hv₁ =>
    cases h₂ with
    | letStep hs₂    => exact False.elim (val_irreducible hv₁ hs₂)
    | letBeta _      => rfl
    | letFail        => cases hv₁
  | letFail =>
    cases h₂ with
    | letStep hs₂    => exact False.elim (fail_irreducible hs₂)
    | letBeta hv₁    => cases hv₁
    | letFail        => rfl
  | ifStep hs₁ ih =>
    cases h₂ with
    | ifStep hs₂     => rw [ih hs₂]
    | ifTrue         => exact False.elim (val_irreducible .vBool hs₁)
    | ifFalse        => exact False.elim (val_irreducible .vBool hs₁)
    | ifFail         => exact False.elim (fail_irreducible hs₁)
  | ifTrue =>
    cases h₂ with
    | ifStep hs₂     => exact False.elim (val_irreducible .vBool hs₂)
    | ifTrue         => rfl
  | ifFalse =>
    cases h₂ with
    | ifStep hs₂     => exact False.elim (val_irreducible .vBool hs₂)
    | ifFalse        => rfl
  | ifFail =>
    cases h₂ with
    | ifStep hs₂     => exact False.elim (fail_irreducible hs₂)
    | ifFail         => rfl
  | mkPairL hs₁ ih =>
    cases h₂ with
    | mkPairL hs₂    => rw [ih hs₂]
    | mkPairR hv₁ _  => exact False.elim (val_irreducible hv₁ hs₁)
    | mkPairVal hv₁ _ => exact False.elim (val_irreducible hv₁ hs₁)
    | mkPairFailL    => exact False.elim (fail_irreducible hs₁)
    | mkPairFailR hv₁ => exact False.elim (val_irreducible hv₁ hs₁)
  | mkPairR hv₁ hs₁ ih =>
    cases h₂ with
    | mkPairL hs₂    => exact False.elim (val_irreducible hv₁ hs₂)
    | mkPairR _ hs₂  => rw [ih hs₂]
    | mkPairVal _ hv₂ => exact False.elim (val_irreducible hv₂ hs₁)
    | mkPairFailL    => cases hv₁
    | mkPairFailR _  => exact False.elim (fail_irreducible hs₁)
  | mkPairVal hv₁ hv₂ =>
    cases h₂ with
    | mkPairL hs₂    => exact False.elim (val_irreducible hv₁ hs₂)
    | mkPairR _ hs₂  => exact False.elim (val_irreducible hv₂ hs₂)
    | mkPairVal _ _  => rfl
    | mkPairFailL    => cases hv₁
    | mkPairFailR _  => cases hv₂
  | mkPairFailL =>
    cases h₂ with
    | mkPairL hs₂    => exact False.elim (fail_irreducible hs₂)
    | mkPairR hv₁ _  => cases hv₁
    | mkPairVal hv₁ _ => cases hv₁
    | mkPairFailL    => rfl
    | mkPairFailR hv₁ => cases hv₁
  | mkPairFailR hv₁ =>
    cases h₂ with
    | mkPairL hs₂    => exact False.elim (val_irreducible hv₁ hs₂)
    | mkPairR _ hs₂  => exact False.elim (fail_irreducible hs₂)
    | mkPairVal _ hv₂ => cases hv₂
    | mkPairFailL    => cases hv₁
    | mkPairFailR _  => rfl
  | fstStep hs₁ ih =>
    cases h₂ with
    | fstStep hs₂    => rw [ih hs₂]
    | fstVal hv₁ hv₂ => exact False.elim (val_irreducible (.vPair hv₁ hv₂) hs₁)
    | fstFail        => exact False.elim (fail_irreducible hs₁)
  | fstVal hv₁ hv₂ =>
    cases h₂ with
    | fstStep hs₂    => exact False.elim (val_irreducible (.vPair hv₁ hv₂) hs₂)
    | fstVal _ _     => rfl
  | fstFail =>
    cases h₂ with
    | fstStep hs₂    => exact False.elim (fail_irreducible hs₂)
    | fstFail        => rfl
  | sndStep hs₁ ih =>
    cases h₂ with
    | sndStep hs₂    => rw [ih hs₂]
    | sndVal hv₁ hv₂ => exact False.elim (val_irreducible (.vPair hv₁ hv₂) hs₁)
    | sndFail        => exact False.elim (fail_irreducible hs₁)
  | sndVal hv₁ hv₂ =>
    cases h₂ with
    | sndStep hs₂    => exact False.elim (val_irreducible (.vPair hv₁ hv₂) hs₂)
    | sndVal _ _     => rfl
  | sndFail =>
    cases h₂ with
    | sndStep hs₂    => exact False.elim (fail_irreducible hs₂)
    | sndFail        => rfl
  | inlStep hs₁ ih =>
    cases h₂ with
    | inlStep hs₂    => rw [ih hs₂]
    | inlVal hv      => exact False.elim (val_irreducible hv hs₁)
    | inlFail        => exact False.elim (fail_irreducible hs₁)
  | inlVal hv =>
    cases h₂ with
    | inlStep hs₂    => exact False.elim (val_irreducible hv hs₂)
    | inlVal _       => rfl
    | inlFail        => cases hv
  | inlFail =>
    cases h₂ with
    | inlStep hs₂    => exact False.elim (fail_irreducible hs₂)
    | inlVal hv      => cases hv
    | inlFail        => rfl
  | inrStep hs₁ ih =>
    cases h₂ with
    | inrStep hs₂    => rw [ih hs₂]
    | inrVal hv      => exact False.elim (val_irreducible hv hs₁)
    | inrFail        => exact False.elim (fail_irreducible hs₁)
  | inrVal hv =>
    cases h₂ with
    | inrStep hs₂    => exact False.elim (val_irreducible hv hs₂)
    | inrVal _       => rfl
    | inrFail        => cases hv
  | inrFail =>
    cases h₂ with
    | inrStep hs₂    => exact False.elim (fail_irreducible hs₂)
    | inrVal hv      => cases hv
    | inrFail        => rfl
  | caseStep hs₁ ih =>
    cases h₂ with
    | caseStep hs₂   => rw [ih hs₂]
    | caseInl hv     => exact False.elim (val_irreducible (.vInl hv) hs₁)
    | caseInr hv     => exact False.elim (val_irreducible (.vInr hv) hs₁)
    | caseFail       => exact False.elim (fail_irreducible hs₁)
  | caseInl hv =>
    cases h₂ with
    | caseStep hs₂   => exact False.elim (val_irreducible (.vInl hv) hs₂)
    | caseInl _      => rfl
  | caseInr hv =>
    cases h₂ with
    | caseStep hs₂   => exact False.elim (val_irreducible (.vInr hv) hs₂)
    | caseInr _      => rfl
  | caseFail =>
    cases h₂ with
    | caseStep hs₂   => exact False.elim (fail_irreducible hs₂)
    | caseFail       => rfl
  | absurdStep hs₁ ih =>
    cases h₂ with
    | absurdStep hs₂ => rw [ih hs₂]
    | absurdFail     => exact False.elim (fail_irreducible hs₁)
  | absurdFail =>
    cases h₂ with
    | absurdStep hs₂ => exact False.elim (fail_irreducible hs₂)
    | absurdFail     => rfl
  | catchStep hs₁ ih =>
    cases h₂ with
    | catchStep hs₂     => rw [ih hs₂]
    | catchVal hv       => exact False.elim (val_irreducible hv hs₁)
    | catchFailHit      => exact False.elim (fail_irreducible hs₁)
    | catchFailMiss _   => exact False.elim (fail_irreducible hs₁)
  | catchVal hv =>
    cases h₂ with
    | catchStep hs₂     => exact False.elim (val_irreducible hv hs₂)
    | catchVal _        => rfl
    | catchFailHit      => cases hv
    | catchFailMiss _   => cases hv
  | catchFailHit =>
    cases h₂ with
    | catchStep hs₂     => exact False.elim (fail_irreducible hs₂)
    | catchVal hv       => cases hv
    | catchFailHit      => rfl
    | catchFailMiss hne => exact False.elim (hne rfl)
  | catchFailMiss hne =>
    cases h₂ with
    | catchStep hs₂     => exact False.elim (fail_irreducible hs₂)
    | catchVal hv       => cases hv
    | catchFailHit      => exact False.elim (hne rfl)
    | catchFailMiss _   => rfl

/-! ## 6. Typing Judgment with Effect Row Subsumption -/

/-- Typing judgment `Γ ⊢ e : T ! E` with effect row subsumption. -/
inductive HasType : Ctx → Expr → Ty → EffRow → Prop where
  | tUnit   {Γ : Ctx} {E : EffRow} : HasType Γ .vUnit .unit E
  | tBool   {Γ : Ctx} {b : Bool} {E : EffRow} : HasType Γ (.vBool b) .bool E
  | tInt    {Γ : Ctx} {n : Int} {E : EffRow} : HasType Γ (.vInt n) .int E
  | tVar    {Γ : Ctx} {i : Nat} {T : Ty} {E : EffRow} : Γ[i]? = some T → HasType Γ (.var i) T E
  | tLam    {Γ : Ctx} {A B : Ty} {body : Expr} {Ef E : EffRow} : HasType (A :: Γ) body B Ef →
              HasType Γ (.vLam A body) (.fn A B Ef) E
  | tVPair  {Γ : Ctx} {v₁ v₂ : Expr} {T₁ T₂ : Ty} {E : EffRow} : IsValue v₁ → IsValue v₂ →
              HasType Γ v₁ T₁ E → HasType Γ v₂ T₂ E →
              HasType Γ (.vPair v₁ v₂) (.pair T₁ T₂) E
  | tVInl   {Γ : Ctx} {v : Expr} {T₁ T₂ : Ty} {E : EffRow} : IsValue v → HasType Γ v T₁ E →
              HasType Γ (.vInl v) (.sum T₁ T₂) E
  | tVInr   {Γ : Ctx} {v : Expr} {T₁ T₂ : Ty} {E : EffRow} : IsValue v → HasType Γ v T₂ E →
              HasType Γ (.vInr v) (.sum T₁ T₂) E
  | tApp    {Γ : Ctx} {e₁ e₂ : Expr} {A B : Ty} {Ef E : EffRow} : HasType Γ e₁ (.fn A B Ef) E →
              HasType Γ e₂ A E →
              EffSub Ef E →
              HasType Γ (.app e₁ e₂) B E
  | tLet    {Γ : Ctx} {e₁ e₂ : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e₁ T₁ E →
              HasType (T₁ :: Γ) e₂ T₂ E →
              HasType Γ (.letIn e₁ e₂) T₂ E
  | tIf     {Γ : Ctx} {c t f : Expr} {T : Ty} {E : EffRow} : HasType Γ c .bool E →
              HasType Γ t T E →
              HasType Γ f T E →
              HasType Γ (.ifElse c t f) T E
  | tMkPair {Γ : Ctx} {e₁ e₂ : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e₁ T₁ E →
              HasType Γ e₂ T₂ E →
              HasType Γ (.mkPair e₁ e₂) (.pair T₁ T₂) E
  | tFst    {Γ : Ctx} {e : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e (.pair T₁ T₂) E →
              HasType Γ (.fst e) T₁ E
  | tSnd    {Γ : Ctx} {e : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e (.pair T₁ T₂) E →
              HasType Γ (.snd e) T₂ E
  | tInl    {Γ : Ctx} {e : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e T₁ E →
              HasType Γ (.inl e) (.sum T₁ T₂) E
  | tInr    {Γ : Ctx} {e : Expr} {T₁ T₂ : Ty} {E : EffRow} : HasType Γ e T₂ E →
              HasType Γ (.inr e) (.sum T₁ T₂) E
  | tCase   {Γ : Ctx} {s l r : Expr} {T₁ T₂ T : Ty} {E : EffRow} : HasType Γ s (.sum T₁ T₂) E →
              HasType (T₁ :: Γ) l T E →
              HasType (T₂ :: Γ) r T E →
              HasType Γ (.caseOf s l r) T E
  | tAbsurd {Γ : Ctx} {e : Expr} {T : Ty} {E : EffRow} : HasType Γ e .never E →
              HasType Γ (.absurd e) T E
  | tFail   {Γ : Ctx} {k : Nat} {T : Ty} {E : EffRow} : k ∈ E →
              HasType Γ (.fail k) T E
  | tCatch  {Γ : Ctx} {body : Expr} {T : Ty} {k : Nat} {E : EffRow} {handler : Expr} :
              HasType Γ body T (k :: E) →
              HasType Γ handler T E →
              HasType Γ (.catch k body handler) T E
  | tSub    {Γ : Ctx} {e : Expr} {T : Ty} {E₁ E₂ : EffRow} : HasType Γ e T E₁ → EffSub E₁ E₂ →
              HasType Γ e T E₂

/-! ## 7. Value Purity, Uninhabitedness of `Never`, and Canonical Forms -/

/-- Any well-typed value is pure (can be typed with the empty effect row `[]`). -/
theorem value_pure {Γ : Ctx} {v : Expr} {T : Ty} {E : EffRow}
    (hv : IsValue v) (hty : HasType Γ v T E) : HasType Γ v T [] := by
  induction hty with
  | tUnit => exact .tUnit
  | tBool => exact .tBool
  | tInt  => exact .tInt
  | tLam hbody => exact .tLam hbody
  | tVPair hv₁ hv₂ _ _ ih₁ ih₂ => exact .tVPair hv₁ hv₂ (ih₁ hv₁) (ih₂ hv₂)
  | tVInl hv₁ _ ih => exact .tVInl hv₁ (ih hv₁)
  | tVInr hv₁ _ ih => exact .tVInr hv₁ (ih hv₁)
  | tSub _ _ ih => exact ih hv
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-- No closed value has type `Ty.never` (⊥). -/
theorem never_uninhabited {v : Expr} {E : EffRow}
    (hv : IsValue v) (hty : HasType [] v .never E) : False := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  generalize hT : Ty.never = T at hty
  induction hty with
  | tSub _ _ ih => exact ih hv hΓ hT
  | tUnit | tBool | tInt | tLam _ | tVPair _ _ _ _ | tVInl _ _ | tVInr _ _ =>
    cases hT
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-- Canonical forms for `Ty.bool`. -/
theorem canonical_forms_bool {v : Expr} {E : EffRow}
    (hv : IsValue v) (hty : HasType [] v .bool E) :
    ∃ b, v = .vBool b := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  generalize hT : Ty.bool = T at hty
  induction hty with
  | tBool => exact ⟨_, rfl⟩
  | tSub _ _ ih => exact ih hv hΓ hT
  | tUnit | tInt | tLam _ | tVPair _ _ _ _ | tVInl _ _ | tVInr _ _ =>
    cases hT
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-- Canonical forms for `Ty.fn`. -/
theorem canonical_forms_fn {v : Expr} {A B : Ty} {Ef E : EffRow}
    (hv : IsValue v) (hty : HasType [] v (.fn A B Ef) E) :
    ∃ body, v = .vLam A body := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  generalize hT : Ty.fn A B Ef = T at hty
  induction hty with
  | tLam _ =>
    cases hT
    exact ⟨_, rfl⟩
  | tSub _ _ ih => exact ih hv hΓ hT
  | tUnit | tBool | tInt | tVPair _ _ _ _ | tVInl _ _ | tVInr _ _ =>
    cases hT
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-- Canonical forms for `Ty.pair`. -/
theorem canonical_forms_pair {v : Expr} {T₁ T₂ : Ty} {E : EffRow}
    (hv : IsValue v) (hty : HasType [] v (.pair T₁ T₂) E) :
    ∃ v₁ v₂, v = .vPair v₁ v₂ ∧ IsValue v₁ ∧ IsValue v₂ := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  generalize hT : Ty.pair T₁ T₂ = T at hty
  induction hty with
  | tVPair hv₁ hv₂ _ _ => exact ⟨_, _, rfl, hv₁, hv₂⟩
  | tSub _ _ ih => exact ih hv hΓ hT
  | tUnit | tBool | tInt | tLam _ | tVInl _ _ | tVInr _ _ =>
    cases hT
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-- Canonical forms for `Ty.sum`. -/
theorem canonical_forms_sum {v : Expr} {T₁ T₂ : Ty} {E : EffRow}
    (hv : IsValue v) (hty : HasType [] v (.sum T₁ T₂) E) :
    (∃ v₁, v = .vInl v₁ ∧ IsValue v₁) ∨ (∃ v₂, v = .vInr v₂ ∧ IsValue v₂) := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  generalize hT : Ty.sum T₁ T₂ = T at hty
  induction hty with
  | tVInl hv₁ _ => exact Or.inl ⟨_, rfl, hv₁⟩
  | tVInr hv₂ _ => exact Or.inr ⟨_, rfl, hv₂⟩
  | tSub _ _ ih => exact ih hv hΓ hT
  | tUnit | tBool | tInt | tLam _ | tVPair _ _ _ _ =>
    cases hT
  | tVar _ | tApp _ _ _ | tLet _ _ | tIf _ _ _ | tMkPair _ _
  | tFst _ | tSnd _ | tInl _ | tInr _ | tCase _ _ _ | tAbsurd _
  | tFail _ | tCatch _ _ => cases hv

/-! ## 8. Inversion Lemmas (Through Effect Row Subsumption) -/

theorem inv_vLam {Γ : Ctx} {A₀ A B : Ty} {body : Expr} {Ef E : EffRow}
    (hty : HasType Γ (.vLam A₀ body) (.fn A B Ef) E) :
    A₀ = A ∧ HasType (A :: Γ) body B Ef := by
  generalize he : Expr.vLam A₀ body = e at hty
  generalize hT : Ty.fn A B Ef = T at hty
  induction hty with
  | tLam hbody =>
    cases he
    cases hT
    exact ⟨rfl, hbody⟩
  | tSub _ _ ih => exact ih he hT
  | _ => cases he

theorem inv_vPair {Γ : Ctx} {v₁ v₂ : Expr} {T₁ T₂ : Ty} {E : EffRow}
    (hty : HasType Γ (.vPair v₁ v₂) (.pair T₁ T₂) E) :
    HasType Γ v₁ T₁ E ∧ HasType Γ v₂ T₂ E := by
  generalize he : Expr.vPair v₁ v₂ = e at hty
  generalize hT : Ty.pair T₁ T₂ = T at hty
  induction hty with
  | tVPair _ _ h₁ h₂ =>
    cases he
    cases hT
    exact ⟨h₁, h₂⟩
  | tSub _ hsub ih =>
    have ⟨h₁, h₂⟩ := ih he hT
    exact ⟨.tSub h₁ hsub, .tSub h₂ hsub⟩
  | _ => cases he

theorem inv_vInl {Γ : Ctx} {v : Expr} {T₁ T₂ : Ty} {E : EffRow}
    (hty : HasType Γ (.vInl v) (.sum T₁ T₂) E) :
    HasType Γ v T₁ E := by
  generalize he : Expr.vInl v = e at hty
  generalize hT : Ty.sum T₁ T₂ = T at hty
  induction hty with
  | tVInl _ h =>
    cases he
    cases hT
    exact h
  | tSub _ hsub ih => exact .tSub (ih he hT) hsub
  | _ => cases he

theorem inv_vInr {Γ : Ctx} {v : Expr} {T₁ T₂ : Ty} {E : EffRow}
    (hty : HasType Γ (.vInr v) (.sum T₁ T₂) E) :
    HasType Γ v T₂ E := by
  generalize he : Expr.vInr v = e at hty
  generalize hT : Ty.sum T₁ T₂ = T at hty
  induction hty with
  | tVInr _ h =>
    cases he
    cases hT
    exact h
  | tSub _ hsub ih => exact .tSub (ih he hT) hsub
  | _ => cases he

theorem inv_fail {Γ : Ctx} {k : Nat} {T : Ty} {E : EffRow}
    (hty : HasType Γ (.fail k) T E) : k ∈ E := by
  generalize he : Expr.fail k = e at hty
  induction hty with
  | tFail hk =>
    cases he
    exact hk
  | tSub _ hsub ih => exact hsub k (ih he)
  | _ => cases he

/-! ## 9. Weakening and Substitution Preservation -/

/-- A type-preserving variable renaming from `Γ` to `Δ`. -/
def Renaming (Γ Δ : Ctx) (ρ : Nat → Nat) : Prop :=
  ∀ i T, Γ[i]? = some T → Δ[ρ i]? = some T

theorem Renaming.lift {Γ Δ : Ctx} {ρ : Nat → Nat} {A : Ty}
    (hρ : Renaming Γ Δ ρ) : Renaming (A :: Γ) (A :: Δ) (liftRen ρ) := by
  intro i T hi
  cases i with
  | zero => exact hi
  | succ n => exact hρ n T hi

/-- Typing is preserved under any type-preserving variable renaming. -/
theorem renaming_preservation {Γ Δ : Ctx} {ρ : Nat → Nat} {e : Expr} {T : Ty} {E : EffRow}
    (hty : HasType Γ e T E) (hρ : Renaming Γ Δ ρ) :
    HasType Δ (rename ρ e) T E := by
  induction hty generalizing Δ ρ with
  | tUnit => exact .tUnit
  | tBool => exact .tBool
  | tInt  => exact .tInt
  | tVar hget => exact .tVar (hρ _ _ hget)
  | tLam _ ih => exact .tLam (ih hρ.lift)
  | tVPair hv₁ hv₂ _ _ ih₁ ih₂ =>
    exact .tVPair (rename_isValue hv₁) (rename_isValue hv₂) (ih₁ hρ) (ih₂ hρ)
  | tVInl hv _ ih => exact .tVInl (rename_isValue hv) (ih hρ)
  | tVInr hv _ ih => exact .tVInr (rename_isValue hv) (ih hρ)
  | tApp _ _ hsub ih₁ ih₂ => exact .tApp (ih₁ hρ) (ih₂ hρ) hsub
  | tLet _ _ ih₁ ih₂ => exact .tLet (ih₁ hρ) (ih₂ hρ.lift)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hρ) (iht hρ) (ihf hρ)
  | tMkPair _ _ ih₁ ih₂ => exact .tMkPair (ih₁ hρ) (ih₂ hρ)
  | tFst _ ih => exact .tFst (ih hρ)
  | tSnd _ ih => exact .tSnd (ih hρ)
  | tInl _ ih => exact .tInl (ih hρ)
  | tInr _ ih => exact .tInr (ih hρ)
  | tCase _ _ _ ihs ihl ihr => exact .tCase (ihs hρ) (ihl hρ.lift) (ihr hρ.lift)
  | tAbsurd _ ih => exact .tAbsurd (ih hρ)
  | tFail hk => exact .tFail hk
  | tCatch _ _ ihb ihh => exact .tCatch (ihb hρ) (ihh hρ)
  | tSub _ hsub ih => exact .tSub (ih hρ) hsub

/-- Context weakening: prepending a binding `A` preserves typing under shift `(· + 1)`. -/
theorem weakening {Γ : Ctx} {A T : Ty} {e : Expr} {E : EffRow}
    (hty : HasType Γ e T E) :
    HasType (A :: Γ) (rename (· + 1) e) T E :=
  renaming_preservation hty (fun _ _ h => h)

/-- A pure type-preserving parallel substitution from `Γ` to `Δ`. -/
def SubstTyping (Γ Δ : Ctx) (σ : Nat → Expr) : Prop :=
  ∀ i T, Γ[i]? = some T → HasType Δ (σ i) T []

theorem SubstTyping.lift {Γ Δ : Ctx} {σ : Nat → Expr} {A : Ty}
    (hσ : SubstTyping Γ Δ σ) : SubstTyping (A :: Γ) (A :: Δ) (liftSub σ) := by
  intro i T hi
  cases i with
  | zero =>
    cases hi
    exact .tVar rfl
  | succ n =>
    exact weakening (hσ n T hi)

/-- Typing is preserved under any pure type-preserving parallel substitution. -/
theorem subst_preservation {Γ Δ : Ctx} {σ : Nat → Expr} {e : Expr} {T : Ty} {E : EffRow}
    (hty : HasType Γ e T E) (hσ : SubstTyping Γ Δ σ) :
    HasType Δ (subst σ e) T E := by
  induction hty generalizing Δ σ with
  | tUnit => exact .tUnit
  | tBool => exact .tBool
  | tInt  => exact .tInt
  | tVar hget => exact .tSub (hσ _ _ hget) (EffSub.nil _)
  | tLam _ ih => exact .tLam (ih hσ.lift)
  | tVPair hv₁ hv₂ _ _ ih₁ ih₂ =>
    exact .tVPair (subst_isValue hv₁) (subst_isValue hv₂) (ih₁ hσ) (ih₂ hσ)
  | tVInl hv _ ih => exact .tVInl (subst_isValue hv) (ih hσ)
  | tVInr hv _ ih => exact .tVInr (subst_isValue hv) (ih hσ)
  | tApp _ _ hsub ih₁ ih₂ => exact .tApp (ih₁ hσ) (ih₂ hσ) hsub
  | tLet _ _ ih₁ ih₂ => exact .tLet (ih₁ hσ) (ih₂ hσ.lift)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hσ) (iht hσ) (ihf hσ)
  | tMkPair _ _ ih₁ ih₂ => exact .tMkPair (ih₁ hσ) (ih₂ hσ)
  | tFst _ ih => exact .tFst (ih hσ)
  | tSnd _ ih => exact .tSnd (ih hσ)
  | tInl _ ih => exact .tInl (ih hσ)
  | tInr _ ih => exact .tInr (ih hσ)
  | tCase _ _ _ ihs ihl ihr => exact .tCase (ihs hσ) (ihl hσ.lift) (ihr hσ.lift)
  | tAbsurd _ ih => exact .tAbsurd (ih hσ)
  | tFail hk => exact .tFail hk
  | tCatch _ _ ihb ihh => exact .tCatch (ihb hσ) (ihh hσ)
  | tSub _ hsub ih => exact .tSub (ih hσ) hsub

/-- Single-variable value substitution preserves typing. -/
theorem subst0_preservation {Γ : Ctx} {A T : Ty} {v e : Expr} {E Ev : EffRow}
    (he : HasType (A :: Γ) e T E) (hv : IsValue v) (hval : HasType Γ v A Ev) :
    HasType Γ (subst0 v e) T E := by
  have hpure : HasType Γ v A [] := value_pure hv hval
  refine subst_preservation he ?_
  intro i U hi
  cases i with
  | zero =>
    cases hi
    exact hpure
  | succ n =>
    exact .tVar hi

/-! ## 10. Subject Reduction (Preservation) -/

/-- Preservation in an arbitrary typing context. -/
theorem preservation_ctx {Γ : Ctx} {e e' : Expr} {T : Ty} {E : EffRow}
    (hty : HasType Γ e T E) (hs : Step e e') :
    HasType Γ e' T E := by
  induction hty generalizing e' with
  | tUnit | tBool | tInt | tVar _ | tLam _ | tVPair _ _ _ _ | tVInl _ _ | tVInr _ _ | tFail _ =>
    cases hs
  | tSub _ hsub ih =>
    exact .tSub (ih hs) hsub
  | tApp h₁ h₂ hsub ih₁ ih₂ =>
    cases hs with
    | appL hs₁ => exact .tApp (ih₁ hs₁) h₂ hsub
    | appR _ hs₂ => exact .tApp h₁ (ih₂ hs₂) hsub
    | appBeta hv₂ =>
      have ⟨_, hbody⟩ := inv_vLam h₁
      exact .tSub (subst0_preservation hbody hv₂ h₂) hsub
    | appFailL => exact .tFail (inv_fail h₁)
    | appFailR _ => exact .tFail (inv_fail h₂)
  | tLet h₁ h₂ ih₁ _ =>
    cases hs with
    | letStep hs₁ => exact .tLet (ih₁ hs₁) h₂
    | letBeta hv₁ => exact subst0_preservation h₂ hv₁ h₁
    | letFail => exact .tFail (inv_fail h₁)
  | tIf hc ht hf ihc _ _ =>
    cases hs with
    | ifStep hsc => exact .tIf (ihc hsc) ht hf
    | ifTrue => exact ht
    | ifFalse => exact hf
    | ifFail => exact .tFail (inv_fail hc)
  | tMkPair h₁ h₂ ih₁ ih₂ =>
    cases hs with
    | mkPairL hs₁ => exact .tMkPair (ih₁ hs₁) h₂
    | mkPairR _ hs₂ => exact .tMkPair h₁ (ih₂ hs₂)
    | mkPairVal hv₁ hv₂ => exact .tVPair hv₁ hv₂ h₁ h₂
    | mkPairFailL => exact .tFail (inv_fail h₁)
    | mkPairFailR _ => exact .tFail (inv_fail h₂)
  | tFst h ih =>
    cases hs with
    | fstStep hs' => exact .tFst (ih hs')
    | fstVal _ _ => exact (inv_vPair h).1
    | fstFail => exact .tFail (inv_fail h)
  | tSnd h ih =>
    cases hs with
    | sndStep hs' => exact .tSnd (ih hs')
    | sndVal _ _ => exact (inv_vPair h).2
    | sndFail => exact .tFail (inv_fail h)
  | tInl h ih =>
    cases hs with
    | inlStep hs' => exact .tInl (ih hs')
    | inlVal hv => exact .tVInl hv h
    | inlFail => exact .tFail (inv_fail h)
  | tInr h ih =>
    cases hs with
    | inrStep hs' => exact .tInr (ih hs')
    | inrVal hv => exact .tVInr hv h
    | inrFail => exact .tFail (inv_fail h)
  | tCase hsc hl hr ihs _ _ =>
    cases hs with
    | caseStep hs' => exact .tCase (ihs hs') hl hr
    | caseInl hv => exact subst0_preservation hl hv (inv_vInl hsc)
    | caseInr hv => exact subst0_preservation hr hv (inv_vInr hsc)
    | caseFail => exact .tFail (inv_fail hsc)
  | tAbsurd h ih =>
    cases hs with
    | absurdStep hs' => exact .tAbsurd (ih hs')
    | absurdFail => exact .tFail (inv_fail h)
  | tCatch hb hh ihb _ =>
    cases hs with
    | catchStep hs' => exact .tCatch (ihb hs') hh
    | catchVal hv => exact .tSub (value_pure hv hb) (EffSub.nil _)
    | catchFailHit => exact hh
    | catchFailMiss hne =>
      have hk := inv_fail hb
      cases hk with
      | head => exact False.elim (hne rfl)
      | tail _ hmem => exact .tFail hmem

/-- Subject Reduction (Preservation) for closed expressions:
    if `⊢ e : T ! E` and `e ⟶ e'`, then `⊢ e' : T ! E`. -/
theorem preservation {e e' : Expr} {T : Ty} {E : EffRow}
    (hty : HasType [] e T E) (hs : Step e e') :
    HasType [] e' T E :=
  preservation_ctx hty hs

/-! ## 11. Progress -/

/-- Progress: every well-typed closed expression is a value, a `fail`, or can take a step. -/
theorem progress {e : Expr} {T : Ty} {E : EffRow}
    (hty : HasType [] e T E) :
    IsValue e ∨ (∃ k, e = .fail k) ∨ (∃ e', Step e e') := by
  generalize hΓ : ([] : Ctx) = Γ at hty
  induction hty with
  | tUnit => exact Or.inl .vUnit
  | tBool => exact Or.inl .vBool
  | tInt  => exact Or.inl .vInt
  | tVar hget =>
    subst hΓ
    cases hget
  | tLam _ => exact Or.inl .vLam
  | tVPair hv₁ hv₂ _ _ => exact Or.inl (.vPair hv₁ hv₂)
  | tVInl hv _ => exact Or.inl (.vInl hv)
  | tVInr hv _ => exact Or.inl (.vInr hv)
  | tApp h₁ h₂ _ ih₁ ih₂ =>
    subst hΓ
    rcases ih₁ rfl with hv₁ | ⟨k, rfl⟩ | ⟨e₁', hs₁⟩
    · rcases ih₂ rfl with hv₂ | ⟨k, rfl⟩ | ⟨e₂', hs₂⟩
      · obtain ⟨body, rfl⟩ := canonical_forms_fn hv₁ h₁
        exact Or.inr (Or.inr ⟨_, .appBeta hv₂⟩)
      · exact Or.inr (Or.inr ⟨_, .appFailR hv₁⟩)
      · exact Or.inr (Or.inr ⟨_, .appR hv₁ hs₂⟩)
    · exact Or.inr (Or.inr ⟨_, .appFailL⟩)
    · exact Or.inr (Or.inr ⟨_, .appL hs₁⟩)
  | tLet _ _ ih₁ _ =>
    subst hΓ
    rcases ih₁ rfl with hv₁ | ⟨k, rfl⟩ | ⟨e₁', hs₁⟩
    · exact Or.inr (Or.inr ⟨_, .letBeta hv₁⟩)
    · exact Or.inr (Or.inr ⟨_, .letFail⟩)
    · exact Or.inr (Or.inr ⟨_, .letStep hs₁⟩)
  | tIf hc _ _ ihc _ _ =>
    subst hΓ
    rcases ihc rfl with hvc | ⟨k, rfl⟩ | ⟨c', hsc⟩
    · obtain ⟨b, rfl⟩ := canonical_forms_bool hvc hc
      cases b with
      | true  => exact Or.inr (Or.inr ⟨_, .ifTrue⟩)
      | false => exact Or.inr (Or.inr ⟨_, .ifFalse⟩)
    · exact Or.inr (Or.inr ⟨_, .ifFail⟩)
    · exact Or.inr (Or.inr ⟨_, .ifStep hsc⟩)
  | tMkPair _ _ ih₁ ih₂ =>
    subst hΓ
    rcases ih₁ rfl with hv₁ | ⟨k, rfl⟩ | ⟨e₁', hs₁⟩
    · rcases ih₂ rfl with hv₂ | ⟨k, rfl⟩ | ⟨e₂', hs₂⟩
      · exact Or.inr (Or.inr ⟨_, .mkPairVal hv₁ hv₂⟩)
      · exact Or.inr (Or.inr ⟨_, .mkPairFailR hv₁⟩)
      · exact Or.inr (Or.inr ⟨_, .mkPairR hv₁ hs₂⟩)
    · exact Or.inr (Or.inr ⟨_, .mkPairFailL⟩)
    · exact Or.inr (Or.inr ⟨_, .mkPairL hs₁⟩)
  | tFst h ih =>
    subst hΓ
    rcases ih rfl with hv | ⟨k, rfl⟩ | ⟨e', hs⟩
    · obtain ⟨v₁, v₂, rfl, hv₁, hv₂⟩ := canonical_forms_pair hv h
      exact Or.inr (Or.inr ⟨_, .fstVal hv₁ hv₂⟩)
    · exact Or.inr (Or.inr ⟨_, .fstFail⟩)
    · exact Or.inr (Or.inr ⟨_, .fstStep hs⟩)
  | tSnd h ih =>
    subst hΓ
    rcases ih rfl with hv | ⟨k, rfl⟩ | ⟨e', hs⟩
    · obtain ⟨v₁, v₂, rfl, hv₁, hv₂⟩ := canonical_forms_pair hv h
      exact Or.inr (Or.inr ⟨_, .sndVal hv₁ hv₂⟩)
    · exact Or.inr (Or.inr ⟨_, .sndFail⟩)
    · exact Or.inr (Or.inr ⟨_, .sndStep hs⟩)
  | tInl _ ih =>
    subst hΓ
    rcases ih rfl with hv | ⟨k, rfl⟩ | ⟨e', hs⟩
    · exact Or.inr (Or.inr ⟨_, .inlVal hv⟩)
    · exact Or.inr (Or.inr ⟨_, .inlFail⟩)
    · exact Or.inr (Or.inr ⟨_, .inlStep hs⟩)
  | tInr _ ih =>
    subst hΓ
    rcases ih rfl with hv | ⟨k, rfl⟩ | ⟨e', hs⟩
    · exact Or.inr (Or.inr ⟨_, .inrVal hv⟩)
    · exact Or.inr (Or.inr ⟨_, .inrFail⟩)
    · exact Or.inr (Or.inr ⟨_, .inrStep hs⟩)
  | tCase hsc _ _ ihs _ _ =>
    subst hΓ
    rcases ihs rfl with hv | ⟨k, rfl⟩ | ⟨s', hs⟩
    · rcases canonical_forms_sum hv hsc with ⟨v₁, rfl, hv₁⟩ | ⟨v₂, rfl, hv₂⟩
      · exact Or.inr (Or.inr ⟨_, .caseInl hv₁⟩)
      · exact Or.inr (Or.inr ⟨_, .caseInr hv₂⟩)
    · exact Or.inr (Or.inr ⟨_, .caseFail⟩)
    · exact Or.inr (Or.inr ⟨_, .caseStep hs⟩)
  | tAbsurd h ih =>
    subst hΓ
    rcases ih rfl with hv | ⟨k, rfl⟩ | ⟨e', hs⟩
    · exact False.elim (never_uninhabited hv h)
    · exact Or.inr (Or.inr ⟨_, .absurdFail⟩)
    · exact Or.inr (Or.inr ⟨_, .absurdStep hs⟩)
  | tFail _ => exact Or.inr (Or.inl ⟨_, rfl⟩)
  | @tCatch _ _ _ k _ _ _ _ ihb _ =>
    subst hΓ
    rcases ihb rfl with hv | ⟨k', rfl⟩ | ⟨b', hs⟩
    · exact Or.inr (Or.inr ⟨_, .catchVal hv⟩)
    · if hEq : k' = k then
        subst hEq
        exact Or.inr (Or.inr ⟨_, .catchFailHit⟩)
      else
        exact Or.inr (Or.inr ⟨_, .catchFailMiss hEq⟩)
    · exact Or.inr (Or.inr ⟨_, .catchStep hs⟩)
  | tSub _ _ ih => exact ih hΓ

/-! ## 12. Multi-Step Type Soundness & Effect Safety -/

/-- Multi-step reduction preserves typing. -/
theorem multi_step_preservation {e e' : Expr} {T : Ty} {E : EffRow}
    (hty : HasType [] e T E) (hms : MultiStep e e') :
    HasType [] e' T E := by
  induction hms with
  | refl => exact hty
  | step hs _ ih => exact ih (preservation hty hs)

/-- Multi-step soundness (Type Safety):
    every state reachable from a well-typed closed expression `⊢ e : T ! E`
    remains well-typed with `T ! E` and is never stuck (it is a value, a `fail`, or can step). -/
theorem multi_step_soundness {e e' : Expr} {T : Ty} {E : EffRow}
    (hty : HasType [] e T E) (hms : MultiStep e e') :
    HasType [] e' T E ∧ (IsValue e' ∨ (∃ k, e' = .fail k) ∨ (∃ e'', Step e' e'')) := by
  have hty' := multi_step_preservation hty hms
  exact ⟨hty', progress hty'⟩

/-- Effect Safety for Pure Expressions:
    a well-typed pure expression (`⊢ e : T ! []`) can never reduce to `fail k`. -/
theorem pure_never_fails {e e' : Expr} {T : Ty}
    (hty : HasType [] e T []) (hms : MultiStep e e') :
    ¬ (∃ k, e' = .fail k) := by
  rintro ⟨k, rfl⟩
  have hty' := multi_step_preservation hty hms
  exact nomatch (inv_fail hty')

/-! ## 13. Shared-Core Rust–Lean Parity Anchor -/

/-- Canonical Rust–Lean shared contract constants anchored in Core λ_Gift.
    Mirrors the frozen Gift v1.0 Rust workspace contract:
    - `surfaceKeywordCount = 22` (frozen surface keyword budget)
    - `gfc1OpcodeCount = 22` (Wall 2 GFC1 proof-certificate opcode table)
    - `cryptoDomainCount = 22` (BLAKE3 domain-separation tag registry)
    - `stackBoundDivisor = 4` (static stack-frame safety divisor) -/
structure SharedCoreParityAnchor where
  surfaceKeywordCount : Nat
  gfc1OpcodeCount     : Nat
  cryptoDomainCount   : Nat
  stackBoundDivisor   : Nat
  deriving DecidableEq, Repr

/-- The canonical frozen Gift v1.0 Rust–Lean parity anchor instance. -/
def canonicalParityAnchor : SharedCoreParityAnchor :=
  { surfaceKeywordCount := 22
    gfc1OpcodeCount     := 22
    cryptoDomainCount   := 22
    stackBoundDivisor   := 4 }

/-- Well-formedness predicate for a Rust–Lean shared-core parity anchor:
    all four contract parameters match the frozen Gift v1.0 Rust constants,
    are strictly positive, the three 22-entry registries agree in cardinality,
    and `stackBoundDivisor` evenly divides the 16 KiB (`16384`-byte) static
    stack budget. -/
def SharedCoreParityAnchor.WellFormed (a : SharedCoreParityAnchor) : Prop :=
  a.surfaceKeywordCount = 22 ∧
  a.gfc1OpcodeCount = 22 ∧
  a.cryptoDomainCount = 22 ∧
  a.stackBoundDivisor = 4 ∧
  a.surfaceKeywordCount > 0 ∧
  a.gfc1OpcodeCount > 0 ∧
  a.cryptoDomainCount > 0 ∧
  a.stackBoundDivisor > 0 ∧
  a.surfaceKeywordCount = a.gfc1OpcodeCount ∧
  a.gfc1OpcodeCount = a.cryptoDomainCount ∧
  16384 % a.stackBoundDivisor = 0

/-- Constructive proof that `canonicalParityAnchor` satisfies every field of
    the shared-core parity contract. -/
theorem canonicalParityAnchor_wellFormed :
    canonicalParityAnchor.WellFormed :=
  ⟨rfl, rfl, rfl, rfl,
   by omega, by omega, by omega, by omega,
   rfl, rfl, rfl⟩

/-- Zero-drift uniqueness: any well-formed `SharedCoreParityAnchor` is
    equal to `canonicalParityAnchor`. -/
theorem SharedCoreParityAnchor.eq_canonical {a : SharedCoreParityAnchor}
    (hwf : a.WellFormed) : a = canonicalParityAnchor := by
  cases a with
  | mk sk op cd sd =>
    unfold WellFormed at hwf
    rcases hwf with ⟨hsk, hop, hcd, hsd, _⟩
    subst hsk
    subst hop
    subst hcd
    subst hsd
    rfl

/-- Constructive stack-frame safety bound: dividing any stack `budget` by
    `canonicalParityAnchor.stackBoundDivisor` never exceeds `budget`, and for
    the canonical 16 KiB (`16384`-byte) budget yields `4096` bytes. -/
theorem canonicalParityAnchor_stack_frame_bound (budget : Nat) :
    budget / canonicalParityAnchor.stackBoundDivisor ≤ budget ∧
    16384 / canonicalParityAnchor.stackBoundDivisor = 4096 :=
  ⟨by unfold canonicalParityAnchor; omega, rfl⟩

/-- Three-way registry cardinality lock: surface keywords, GFC1 opcodes, and
    crypto domain-separation tags share the exact frozen count (`22`). -/
theorem canonicalParityAnchor_tri_registry_lock :
    canonicalParityAnchor.surfaceKeywordCount = canonicalParityAnchor.gfc1OpcodeCount ∧
    canonicalParityAnchor.gfc1OpcodeCount = canonicalParityAnchor.cryptoDomainCount ∧
    canonicalParityAnchor.surfaceKeywordCount = 22 :=
  ⟨rfl, rfl, rfl⟩

end GiftCore

/-! ## 14. Axiom Audit -/

