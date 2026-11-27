-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(TypeAndEffectSoundness)
/-
  Gift38_LogicalRelationsStrongNorm.lean
  ==============================================================================
  Tait / Girard Logical Relations & Strong Normalization
  (Guaranteed Termination of Pure Zone A `core_m0` Calculus)

  Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib,
  zero `sorry`, zero custom `axiom`, zero `admit`).

  Contents:
    1. Pure Zone A `core_m0` Simply-Typed λ-Calculus (types, de Bruijn terms, values)
    2. Renaming & Parallel Substitution Algebra (Autosubst-style identities)
    3. Call-by-Value Small-Step Semantics, Determinism, and Multi-Step Closure
    4. Halting Predicate, Normal-Form Uniqueness, and Non-Divergence
    5. Typing Relation (`HasType`) for Pure `core_m0`
    6. Tait / Girard Logical Relation (`Reducible`) & Step Closure (Back & Forward)
    7. Fundamental Lemma of Logical Relations (`fundamental_lemma`)
    8. Guaranteed Termination & Strong Normalization (`pure_core_m0_terminates`,
       `pure_core_m0_no_divergence`, `pure_core_m0_unique_value`)
    9. Axiom Audit (`#print axioms`)
-/

namespace Gift38_LogicalRelationsStrongNorm

-- ============================================================================
-- 1. Pure Zone A `core_m0` Syntax & Values
-- ============================================================================

/-- Simple types of pure Zone A `core_m0`. -/
inductive Ty : Type where
  | base : Ty
  | arr  : Ty → Ty → Ty
  deriving DecidableEq, Repr

/-- De Bruijn indexed terms of pure Zone A `core_m0`. -/
inductive Term : Type where
  | var  : Nat → Term
  | unit : Term
  | lam  : Term → Term
  | app  : Term → Term → Term
  deriving DecidableEq, Repr

/-- Call-by-value canonical values. -/
inductive IsVal : Term → Prop where
  | unit : IsVal .unit
  | lam  (body : Term) : IsVal (.lam body)

-- ============================================================================
-- 2. Renaming & Parallel Substitution Algebra
-- ============================================================================

/-- Variable renaming `Nat → Nat`. -/
abbrev Ren := Nat → Nat

/-- Parallel substitution `Nat → Term`. -/
abbrev Subst := Nat → Term

/-- Lift a renaming under a binder. -/
def upRen (ξ : Ren) : Ren
  | 0     => 0
  | n + 1 => ξ n + 1

/-- Apply a renaming to a term. -/
def ren (ξ : Ren) : Term → Term
  | .var n     => .var (ξ n)
  | .unit      => .unit
  | .lam body  => .lam (ren (upRen ξ) body)
  | .app e1 e2 => .app (ren ξ e1) (ren ξ e2)

/-- Lift a parallel substitution under a binder. -/
def up (σ : Subst) : Subst
  | 0     => .var 0
  | n + 1 => ren (· + 1) (σ n)

/-- Apply a parallel substitution to a term. -/
def subst (σ : Subst) : Term → Term
  | .var n     => σ n
  | .unit      => .unit
  | .lam body  => .lam (subst (up σ) body)
  | .app e1 e2 => .app (subst σ e1) (subst σ e2)

/-- Extend a substitution by binding index `0` to `v`. -/
def scons (v : Term) (σ : Subst) : Subst
  | 0     => v
  | n + 1 => σ n

/-- Identity substitution `n ↦ var n`. -/
def idSubst : Subst := Term.var

/-- Single-variable β-substitution `[0 ↦ v]`. -/
def subst0 (v : Term) (body : Term) : Term :=
  subst (scons v idSubst) body

theorem upRen_ext {ξ1 ξ2 : Ren} (h : ∀ n, ξ1 n = ξ2 n) :
    ∀ n, upRen ξ1 n = upRen ξ2 n
  | 0     => rfl
  | n + 1 => congrArg (· + 1) (h n)

theorem ren_ext {ξ1 ξ2 : Ren} (h : ∀ n, ξ1 n = ξ2 n) :
    ∀ t, ren ξ1 t = ren ξ2 t
  | .var n     => congrArg Term.var (h n)
  | .unit      => rfl
  | .lam body  => congrArg Term.lam (ren_ext (upRen_ext h) body)
  | .app e1 e2 => by
      simp only [ren]
      rw [ren_ext h e1, ren_ext h e2]

theorem upRen_id : ∀ n, upRen id n = id n
  | 0     => rfl
  | _ + 1 => rfl

theorem ren_id : ∀ t, ren id t = t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [ren]
      rw [ren_ext upRen_id, ren_id]
  | .app e1 e2 => by
      simp only [ren]
      rw [ren_id e1, ren_id e2]

theorem upRen_comp (ξ2 ξ1 : Ren) :
    ∀ n, upRen (ξ2 ∘ ξ1) n = upRen ξ2 (upRen ξ1 n)
  | 0     => rfl
  | _ + 1 => rfl

theorem ren_ren (ξ2 ξ1 : Ren) :
    ∀ t, ren ξ2 (ren ξ1 t) = ren (ξ2 ∘ ξ1) t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [ren]
      rw [ren_ren (upRen ξ2) (upRen ξ1) body]
      exact congrArg Term.lam (ren_ext (fun n => (upRen_comp ξ2 ξ1 n).symm) body)
  | .app e1 e2 => by
      simp only [ren]
      rw [ren_ren ξ2 ξ1 e1, ren_ren ξ2 ξ1 e2]

theorem up_ext {σ1 σ2 : Subst} (h : ∀ n, σ1 n = σ2 n) :
    ∀ n, up σ1 n = up σ2 n
  | 0     => rfl
  | n + 1 => congrArg (ren (· + 1)) (h n)

theorem subst_ext {σ1 σ2 : Subst} (h : ∀ n, σ1 n = σ2 n) :
    ∀ t, subst σ1 t = subst σ2 t
  | .var n     => h n
  | .unit      => rfl
  | .lam body  => congrArg Term.lam (subst_ext (up_ext h) body)
  | .app e1 e2 => by
      simp only [subst]
      rw [subst_ext h e1, subst_ext h e2]

theorem up_idSubst : ∀ n, up idSubst n = idSubst n
  | 0     => rfl
  | _ + 1 => rfl

theorem subst_id : ∀ t, subst idSubst t = t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [subst]
      rw [subst_ext up_idSubst, subst_id]
  | .app e1 e2 => by
      simp only [subst]
      rw [subst_id e1, subst_id e2]

theorem up_comp_ren (σ : Subst) (ξ : Ren) :
    ∀ n, up σ (upRen ξ n) = up (fun k => σ (ξ k)) n
  | 0     => rfl
  | _ + 1 => rfl

theorem subst_ren (σ : Subst) (ξ : Ren) :
    ∀ t, subst σ (ren ξ t) = subst (fun n => σ (ξ n)) t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [ren, subst]
      rw [subst_ren (up σ) (upRen ξ) body]
      exact congrArg Term.lam (subst_ext (up_comp_ren σ ξ) body)
  | .app e1 e2 => by
      simp only [ren, subst]
      rw [subst_ren σ ξ e1, subst_ren σ ξ e2]

theorem ren_up (ξ : Ren) (σ : Subst) :
    ∀ n, ren (upRen ξ) (up σ n) = up (fun k => ren ξ (σ k)) n
  | 0     => rfl
  | n + 1 => by
      simp only [up]
      rw [ren_ren (upRen ξ) (· + 1) (σ n), ren_ren (· + 1) ξ (σ n)]
      exact ren_ext (fun _ => rfl) (σ n)

theorem ren_subst (ξ : Ren) (σ : Subst) :
    ∀ t, ren ξ (subst σ t) = subst (fun n => ren ξ (σ n)) t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [subst, ren]
      rw [ren_subst (upRen ξ) (up σ) body]
      exact congrArg Term.lam (subst_ext (ren_up ξ σ) body)
  | .app e1 e2 => by
      simp only [subst, ren]
      rw [ren_subst ξ σ e1, ren_subst ξ σ e2]

theorem subst_up (τ σ : Subst) :
    ∀ n, subst (up τ) (up σ n) = up (fun k => subst τ (σ k)) n
  | 0     => rfl
  | n + 1 => by
      simp only [up]
      rw [subst_ren (up τ) (· + 1) (σ n)]
      rw [ren_subst (· + 1) τ (σ n)]
      exact subst_ext (fun _ => rfl) (σ n)

theorem subst_subst (τ σ : Subst) :
    ∀ t, subst τ (subst σ t) = subst (fun n => subst τ (σ n)) t
  | .var _     => rfl
  | .unit      => rfl
  | .lam body  => by
      simp only [subst]
      rw [subst_subst (up τ) (up σ) body]
      exact congrArg Term.lam (subst_ext (subst_up τ σ) body)
  | .app e1 e2 => by
      simp only [subst]
      rw [subst_subst τ σ e1, subst_subst τ σ e2]

/-- Key β-interaction identity: substituting `v` for `0` after `up σ`
    equals parallel substitution with `scons v σ`. -/
theorem subst0_up (v : Term) (σ : Subst) (body : Term) :
    subst0 v (subst (up σ) body) = subst (scons v σ) body := by
  unfold subst0
  rw [subst_subst (scons v idSubst) (up σ) body]
  apply subst_ext
  intro n
  cases n with
  | zero => rfl
  | succ k =>
      simp only [up, scons]
      rw [subst_ren (scons v idSubst) (· + 1) (σ k)]
      exact subst_id (σ k)

-- ============================================================================
-- 3. Call-by-Value Small-Step Semantics & Multi-Step Closure
-- ============================================================================

/-- Deterministic left-to-right call-by-value small-step reduction. -/
inductive Step : Term → Term → Prop where
  | appL {e1 e1' e2 : Term} :
      Step e1 e1' → Step (.app e1 e2) (.app e1' e2)
  | appR {v1 e2 e2' : Term} :
      IsVal v1 → Step e2 e2' → Step (.app v1 e2) (.app v1 e2')
  | beta {body v : Term} :
      IsVal v → Step (.app (.lam body) v) (subst0 v body)

/-- Reflexive-transitive closure of `Step`. -/
inductive MultiStep : Term → Term → Prop where
  | refl (e : Term) : MultiStep e e
  | step {e1 e2 e3 : Term} : Step e1 e2 → MultiStep e2 e3 → MultiStep e1 e3

theorem val_no_step {v e' : Term} (hv : IsVal v) (hs : Step v e') : False := by
  cases hv <;> cases hs

/-- Small-step CBV reduction is deterministic. -/
theorem step_deterministic {e e1 e2 : Term} (h1 : Step e e1) (h2 : Step e e2) :
    e1 = e2 := by
  induction h1 generalizing e2 with
  | appL h1l ih =>
      cases h2 with
      | appL h2l => exact congrArg (fun t => Term.app t _) (ih h2l)
      | appR hv _ => exact False.elim (val_no_step hv h1l)
      | beta _ => exact False.elim (val_no_step (.lam _) h1l)
  | appR hv1 h1r ih =>
      cases h2 with
      | appL h2l => exact False.elim (val_no_step hv1 h2l)
      | appR _ h2r => exact congrArg (Term.app _) (ih h2r)
      | beta hv2 => exact False.elim (val_no_step hv2 h1r)
  | beta hv =>
      cases h2 with
      | appL h2l => exact False.elim (val_no_step (.lam _) h2l)
      | appR _ h2r => exact False.elim (val_no_step hv h2r)
      | beta _ => rfl

theorem MultiStep.trans {e1 e2 e3 : Term}
    (h1 : MultiStep e1 e2) (h2 : MultiStep e2 e3) : MultiStep e1 e3 := by
  induction h1 with
  | refl => exact h2
  | step hs _ ih => exact .step hs (ih h2)

theorem MultiStep.appL {e1 e1' e2 : Term} (h : MultiStep e1 e1') :
    MultiStep (.app e1 e2) (.app e1' e2) := by
  induction h with
  | refl => exact .refl _
  | step hs _ ih => exact .step (.appL hs) ih

theorem MultiStep.appR {v1 e2 e2' : Term} (hv1 : IsVal v1) (h : MultiStep e2 e2') :
    MultiStep (.app v1 e2) (.app v1 e2') := by
  induction h with
  | refl => exact .refl _
  | step hs _ ih => exact .step (.appR hv1 hs) ih

-- ============================================================================
-- 4. Halting Predicate, Value Uniqueness, and Non-Divergence
-- ============================================================================

/-- A term halts if it reduces in finitely many steps to a value. -/
def Halts (e : Term) : Prop :=
  ∃ v, IsVal v ∧ MultiStep e v

theorem halts_of_val {v : Term} (hv : IsVal v) : Halts v :=
  ⟨v, hv, .refl v⟩

theorem halts_closed_under_step_back {e e' : Term}
    (hs : Step e e') (hh : Halts e') : Halts e := by
  rcases hh with ⟨v, hv, hms⟩
  exact ⟨v, hv, .step hs hms⟩

theorem halts_closed_under_step_fwd {e e' : Term}
    (hs : Step e e') (hh : Halts e) : Halts e' := by
  rcases hh with ⟨v, hv, hms⟩
  cases hms with
  | refl => exact False.elim (val_no_step hv hs)
  | step hs2 hms2 =>
      have heq : e' = _ := step_deterministic hs hs2
      rw [heq]
      exact ⟨v, hv, hms2⟩

/-- Evaluation to a value is unique under deterministic CBV reduction. -/
theorem multistep_val_unique {e v1 v2 : Term}
    (h1 : MultiStep e v1) (hv1 : IsVal v1)
    (h2 : MultiStep e v2) (hv2 : IsVal v2) : v1 = v2 := by
  induction h1 with
  | refl =>
      cases h2 with
      | refl => rfl
      | step hs _ => exact False.elim (val_no_step hv1 hs)
  | step hs1 _ ih =>
      cases h2 with
      | refl => exact False.elim (val_no_step hv2 hs1)
      | step hs2 hms2 =>
          have heq := step_deterministic hs1 hs2
          rw [heq] at ih
          exact ih hv1 hms2

/-- A halting term cannot admit an infinite reduction sequence. -/
theorem halts_no_infinite_reduction {e : Term} (hh : Halts e) :
    ∀ f : Nat → Term, f 0 = e → (∀ i, Step (f i) (f (i + 1))) → False := by
  rcases hh with ⟨v, hv, hms⟩
  induction hms with
  | refl =>
      intro f hf0 hsteps
      have hs0 := hsteps 0
      rw [hf0] at hs0
      exact val_no_step hv hs0
  | step hs _ ih =>
      intro f hf0 hsteps
      have hs0 := hsteps 0
      rw [hf0] at hs0
      have hf1 : f 1 = _ := step_deterministic hs0 hs
      exact ih hv (fun i => f (i + 1)) hf1 (fun i => hsteps (i + 1))

-- ============================================================================
-- 5. Typing Relation for Pure Zone A `core_m0`
-- ============================================================================

/-- Typing context mapping de Bruijn indices to types. -/
abbrev Ctx := List Ty

/-- Simply-typed `core_m0` typing judgment `Γ ⊢ e : T`. -/
inductive HasType : Ctx → Term → Ty → Prop where
  | var {Γ : Ctx} {n : Nat} {T : Ty} :
      Γ[n]? = some T → HasType Γ (.var n) T
  | unit {Γ : Ctx} :
      HasType Γ .unit .base
  | lam {Γ : Ctx} {A B : Ty} {body : Term} :
      HasType (A :: Γ) body B → HasType Γ (.lam body) (.arr A B)
  | app {Γ : Ctx} {A B : Ty} {e1 e2 : Term} :
      HasType Γ e1 (.arr A B) → HasType Γ e2 A → HasType Γ (.app e1 e2) B

-- ============================================================================
-- 6. Tait / Girard Logical Relation (`Reducible`)
-- ============================================================================

/-- Unary Tait / Girard logical relation (reducibility candidates),
    defined by structural recursion on `Ty`. -/
def Reducible : Ty → Term → Prop
  | .base,    e => Halts e
  | .arr A B, e => Halts e ∧ ∀ v, IsVal v → Reducible A v → Reducible B (.app e v)

/-- Every reducible term halts to a value. -/
theorem reducible_halts {T : Ty} {e : Term} (hr : Reducible T e) : Halts e := by
  cases T with
  | base => exact hr
  | arr A B => exact hr.1

/-- Reducibility is closed under backward deterministic CBV reduction. -/
theorem reducible_closed_under_step_back {T : Ty} {e e' : Term}
    (hs : Step e e') (hr : Reducible T e') : Reducible T e := by
  induction T generalizing e e' with
  | base =>
      exact halts_closed_under_step_back hs hr
  | arr A B _ ihB =>
      refine ⟨halts_closed_under_step_back hs hr.1, ?_⟩
      intro v hv hrv
      exact ihB (.appL hs) (hr.2 v hv hrv)

/-- Reducibility is closed under forward deterministic CBV reduction. -/
theorem reducible_closed_under_step_fwd {T : Ty} {e e' : Term}
    (hs : Step e e') (hr : Reducible T e) : Reducible T e' := by
  induction T generalizing e e' with
  | base =>
      exact halts_closed_under_step_fwd hs hr
  | arr A B _ ihB =>
      refine ⟨halts_closed_under_step_fwd hs hr.1, ?_⟩
      intro v hv hrv
      exact ihB (.appL hs) (hr.2 v hv hrv)

/-- Reducibility is closed under backward multi-step reduction. -/
theorem reducible_closed_under_multistep_back {T : Ty} {e e' : Term}
    (hms : MultiStep e e') (hr : Reducible T e') : Reducible T e := by
  induction hms with
  | refl => exact hr
  | step hs _ ih => exact reducible_closed_under_step_back hs (ih hr)

/-- Reducibility is closed under forward multi-step reduction. -/
theorem reducible_closed_under_multistep_fwd {T : Ty} {e e' : Term}
    (hms : MultiStep e e') (hr : Reducible T e) : Reducible T e' := by
  induction hms with
  | refl => exact hr
  | step hs _ ih => exact ih (reducible_closed_under_step_fwd hs hr)

-- ============================================================================
-- 7. Fundamental Lemma of Logical Relations
-- ============================================================================

/-- Closing value substitution invariant: every variable in `Γ` is mapped
    to a reducible value of its corresponding type. -/
def EnvRed (Γ : Ctx) (σ : Subst) : Prop :=
  ∀ n T, Γ[n]? = some T → IsVal (σ n) ∧ Reducible T (σ n)

theorem envRed_nil : EnvRed [] idSubst := by
  intro n T h
  cases n <;> cases h

theorem envRed_cons {Γ : Ctx} {σ : Subst} {A : Ty} {v : Term}
    (hσ : EnvRed Γ σ) (hv : IsVal v) (hrv : Reducible A v) :
    EnvRed (A :: Γ) (scons v σ) := by
  intro n T h
  cases n with
  | zero =>
      cases h
      exact ⟨hv, hrv⟩
  | succ k =>
      exact hσ k T h

/-- **Fundamental Lemma of Logical Relations**:
    If `Γ ⊢ e : T` and `σ` maps every variable in `Γ` to a reducible value,
    then `subst σ e` is reducible at type `T`. -/
theorem fundamental_lemma {Γ : Ctx} {e : Term} {T : Ty}
    (ht : HasType Γ e T) :
    ∀ {σ : Subst}, EnvRed Γ σ → Reducible T (subst σ e) := by
  induction ht with
  | var hlookup =>
      intro σ hσ
      exact (hσ _ _ hlookup).2
  | unit =>
      intro σ _
      exact halts_of_val .unit
  | @lam _ _ _ body _ ih =>
      intro σ hσ
      refine ⟨halts_of_val (.lam _), ?_⟩
      intro v hv hrv
      have hstep : Step (.app (.lam (subst (up σ) body)) v)
                        (subst0 v (subst (up σ) body)) := .beta hv
      apply reducible_closed_under_step_back hstep
      rw [subst0_up]
      exact ih (envRed_cons hσ hv hrv)
  | @app _ _ _ e1 e2 _ _ ih1 ih2 =>
      intro σ hσ
      have hr1 := ih1 hσ
      have hr2 := ih2 hσ
      rcases reducible_halts hr1 with ⟨v1, hv1, hms1⟩
      rcases reducible_halts hr2 with ⟨v2, hv2, hms2⟩
      have hrv1 := reducible_closed_under_multistep_fwd hms1 hr1
      have hrv2 := reducible_closed_under_multistep_fwd hms2 hr2
      have hrapp := hrv1.2 v2 hv2 hrv2
      have hms : MultiStep (.app (subst σ e1) (subst σ e2)) (.app v1 v2) :=
        MultiStep.trans (MultiStep.appL hms1) (MultiStep.appR hv1 hms2)
      exact reducible_closed_under_multistep_back hms hrapp

-- ============================================================================
-- 8. Strong Normalization / Guaranteed Termination of Pure Zone A `core_m0`
-- ============================================================================

/-- **Strong Normalization / Guaranteed Termination Theorem**:
    Every well-typed closed pure `core_m0` expression `[] ⊢ e : T` terminates
    to a canonical value (`Halts e`). -/
theorem pure_core_m0_terminates {e : Term} {T : Ty} (ht : HasType [] e T) :
    Halts e := by
  have hr : Reducible T (subst idSubst e) := fundamental_lemma ht envRed_nil
  rw [subst_id] at hr
  exact reducible_halts hr

/-- **No Divergence Corollary**:
    No well-typed closed pure `core_m0` expression can take an infinite
    sequence of reduction steps. -/
theorem pure_core_m0_no_divergence {e : Term} {T : Ty} (ht : HasType [] e T) :
    ∀ f : Nat → Term, f 0 = e → (∀ i, Step (f i) (f (i + 1))) → False :=
  halts_no_infinite_reduction (pure_core_m0_terminates ht)

/-- **Deterministic Value Convergence Corollary**:
    Every well-typed closed pure `core_m0` expression evaluates to a unique
    canonical value. -/
theorem pure_core_m0_unique_value {e : Term} {T : Ty} (ht : HasType [] e T) :
    ∃ v, IsVal v ∧ MultiStep e v ∧ ∀ v', IsVal v' → MultiStep e v' → v' = v := by
  rcases pure_core_m0_terminates ht with ⟨v, hv, hms⟩
  exact ⟨v, hv, hms, fun v' hv' hms' => multistep_val_unique hms' hv' hms hv⟩

end Gift38_LogicalRelationsStrongNorm

-- ============================================================================
-- 9. Axiom Audit
-- ============================================================================

#print axioms Gift38_LogicalRelationsStrongNorm.reducible_halts
#print axioms Gift38_LogicalRelationsStrongNorm.reducible_closed_under_step_back
#print axioms Gift38_LogicalRelationsStrongNorm.reducible_closed_under_step_fwd
#print axioms Gift38_LogicalRelationsStrongNorm.fundamental_lemma
#print axioms Gift38_LogicalRelationsStrongNorm.pure_core_m0_terminates
#print axioms Gift38_LogicalRelationsStrongNorm.pure_core_m0_no_divergence
#print axioms Gift38_LogicalRelationsStrongNorm.pure_core_m0_unique_value
