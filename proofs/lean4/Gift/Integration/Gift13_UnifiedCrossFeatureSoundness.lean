-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-CONST-00) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! Gift13: Unified Cross-Feature Soundness (Core λ_Gift, Heap, EffRow, Mode 3 IFC). -/

namespace Gift13

/-! ## 1. Security Lattice, Effect Rows, and Types -/

inductive Sec where
  | low
  | high
  deriving DecidableEq, Repr

namespace Sec

def le : Sec → Sec → Prop
  | .low, _ | .high, .high => True
  | .high, .low => False

def join : Sec → Sec → Sec
  | .low, l => l
  | .high, _ => .high

theorem le_refl (l : Sec) : le l l := by
  cases l <;> trivial

theorem le_trans {a b c : Sec} (h1 : le a b) (h2 : le b c) : le a c := by
  cases a <;> cases b <;> cases c <;> simp [le] at *

theorem le_join_left (a b : Sec) : le a (join a b) := by
  cases a <;> cases b <;> trivial

theorem join_mono_left {a b : Sec} (c : Sec) (h : le a b) : le (join a c) (join b c) := by
  cases a <;> cases b <;> cases c <;> simp [le, join] at *

theorem high_le_iff {l : Sec} : le .high l ↔ l = .high := by
  cases l <;> simp [le]

theorem le_high (l : Sec) : le l .high := by
  cases l <;> trivial

end Sec

inductive Eff where
  | io
  | db
  | custom (id : Nat)
  deriving DecidableEq, Repr

abbrev EffRow := List Eff

def EffSub (E1 E2 : EffRow) : Prop := ∀ ef, ef ∈ E1 → ef ∈ E2

theorem effSub_refl (E : EffRow) : EffSub E E := fun _ h => h

theorem effSub_trans {E1 E2 E3 : EffRow} (h1 : EffSub E1 E2) (h2 : EffSub E2 E3) :
    EffSub E1 E3 :=
  fun ef h => h2 ef (h1 ef h)

theorem effSub_cons {ef : Eff} {E1 E2 : EffRow} (h : EffSub E1 E2) :
    EffSub (ef :: E1) (ef :: E2) := by
  intro x hx
  cases hx with
  | head => exact List.Mem.head _
  | tail _ htail => exact List.Mem.tail _ (h x htail)

inductive Ty where
  | unit
  | int (l : Sec)
  | bool (l : Sec)
  | ref (l : Sec)
  | fn (arg : Ty) (ret : Ty) (eff : EffRow)
  deriving DecidableEq, Repr

/-! ## 2. Unified AST, Values, Renaming, and Substitution -/

inductive Expr where
  | vUnit
  | vInt (n : Int)
  | vBool (b : Bool)
  | vLoc (idx : Nat)
  | vLam (argTy : Ty) (body : Expr)
  | var (x : Nat)
  | app (e1 e2 : Expr)
  | letIn (e1 e2 : Expr)
  | ifElse (c t f : Expr)
  | alloc (l : Sec) (e : Expr)
  | deref (e : Expr)
  | assign (e1 e2 : Expr)
  | perform (ef : Eff) (e : Expr)
  | handle (ef : Eff) (e_body e_handler : Expr)
  deriving DecidableEq, Repr

inductive IsVal : Expr → Prop where
  | vUnit : IsVal .vUnit
  | vInt (n : Int) : IsVal (.vInt n)
  | vBool (b : Bool) : IsVal (.vBool b)
  | vLoc (idx : Nat) : IsVal (.vLoc idx)
  | vLam (argTy : Ty) (body : Expr) : IsVal (.vLam argTy body)

def liftRen (ρ : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => ρ n + 1

def rename (ρ : Nat → Nat) : Expr → Expr
  | .vUnit => .vUnit
  | .vInt n => .vInt n
  | .vBool b => .vBool b
  | .vLoc idx => .vLoc idx
  | .vLam argTy body => .vLam argTy (rename (liftRen ρ) body)
  | .var x => .var (ρ x)
  | .app e1 e2 => .app (rename ρ e1) (rename ρ e2)
  | .letIn e1 e2 => .letIn (rename ρ e1) (rename (liftRen ρ) e2)
  | .ifElse c t f => .ifElse (rename ρ c) (rename ρ t) (rename ρ f)
  | .alloc l e => .alloc l (rename ρ e)
  | .deref e => .deref (rename ρ e)
  | .assign e1 e2 => .assign (rename ρ e1) (rename ρ e2)
  | .perform ef e => .perform ef (rename ρ e)
  | .handle ef eb eh => .handle ef (rename ρ eb) (rename ρ eh)

def liftSubst (σ : Nat → Expr) : Nat → Expr
  | 0 => .var 0
  | n + 1 => rename (· + 1) (σ n)

def subst (σ : Nat → Expr) : Expr → Expr
  | .vUnit => .vUnit
  | .vInt n => .vInt n
  | .vBool b => .vBool b
  | .vLoc idx => .vLoc idx
  | .vLam argTy body => .vLam argTy (subst (liftSubst σ) body)
  | .var x => σ x
  | .app e1 e2 => .app (subst σ e1) (subst σ e2)
  | .letIn e1 e2 => .letIn (subst σ e1) (subst (liftSubst σ) e2)
  | .ifElse c t f => .ifElse (subst σ c) (subst σ t) (subst σ f)
  | .alloc l e => .alloc l (subst σ e)
  | .deref e => .deref (subst σ e)
  | .assign e1 e2 => .assign (subst σ e1) (subst σ e2)
  | .perform ef e => .perform ef (subst σ e)
  | .handle ef eb eh => .handle ef (subst σ eb) (subst σ eh)

def subst0 (v : Expr) (e : Expr) : Expr :=
  subst (fun
    | 0 => v
    | n + 1 => .var n) e

/-! ## 3. Unified Heap Store & Small-Step Operational Semantics -/

abbrev Store := List (Sec × Int)
abbrev StoreTy := List Sec
abbrev Ctx := List Ty

theorem getElem?_eq_some_lt {α : Type} {xs : List α} {idx : Nat} {a : α}
    (h : xs[idx]? = some a) : idx < xs.length := by
  cases Nat.lt_or_ge idx xs.length with
  | inl hlt => exact hlt
  | inr hge =>
    rw [List.getElem?_eq_none hge] at h
    cases h

def StoreWellTyped (St : StoreTy) (σ : Store) : Prop := σ.map Prod.fst = St

def StoreExt (St St' : StoreTy) : Prop :=
  ∀ (idx : Nat) (l : Sec), St[idx]? = some l → St'[idx]? = some l

theorem storeExt_refl (St : StoreTy) : StoreExt St St := fun _ _ h => h

theorem storeExt_trans {St1 St2 St3 : StoreTy} (h1 : StoreExt St1 St2) (h2 : StoreExt St2 St3) :
    StoreExt St1 St3 :=
  fun idx l h => h2 idx l (h1 idx l h)

theorem storeExt_append (St : StoreTy) (l : Sec) : StoreExt St (St ++ [l]) := by
  intro idx l' h
  rw [List.getElem?_append_left (getElem?_eq_some_lt h)]
  exact h

def LowCellsPreserved (σ σ' : Store) : Prop :=
  ∀ (idx : Nat) (n : Int), (σ[idx]? = some (Sec.low, n) ↔ σ'[idx]? = some (Sec.low, n))

theorem lowCellsPreserved_refl (σ : Store) : LowCellsPreserved σ σ := fun _ _ => Iff.rfl

theorem lowCellsPreserved_trans {σ1 σ2 σ3 : Store}
    (h1 : LowCellsPreserved σ1 σ2) (h2 : LowCellsPreserved σ2 σ3) :
    LowCellsPreserved σ1 σ3 :=
  fun idx n => (h1 idx n).trans (h2 idx n)

inductive Step : (Expr × Store) → (Expr × Store) → Prop where
  | sAppStep1 {e1 e1' e2 : Expr} {σ σ' : Store} :
      Step (e1, σ) (e1', σ') → Step (.app e1 e2, σ) (.app e1' e2, σ')
  | sAppStep2 {v1 e2 e2' : Expr} {σ σ' : Store} :
      IsVal v1 → Step (e2, σ) (e2', σ') → Step (.app v1 e2, σ) (.app v1 e2', σ')
  | sAppBeta {argTy : Ty} {body v2 : Expr} {σ : Store} :
      IsVal v2 → Step (.app (.vLam argTy body) v2, σ) (subst0 v2 body, σ)
  | sAppPerf1 {ef : Eff} {v e2 : Expr} {σ : Store} :
      IsVal v → Step (.app (.perform ef v) e2, σ) (.perform ef v, σ)
  | sAppPerf2 {ef : Eff} {v1 v : Expr} {σ : Store} :
      IsVal v1 → IsVal v → Step (.app v1 (.perform ef v), σ) (.perform ef v, σ)
  | sLetStep {e1 e1' e2 : Expr} {σ σ' : Store} :
      Step (e1, σ) (e1', σ') → Step (.letIn e1 e2, σ) (.letIn e1' e2, σ')
  | sLetBeta {v1 e2 : Expr} {σ : Store} :
      IsVal v1 → Step (.letIn v1 e2, σ) (subst0 v1 e2, σ)
  | sLetPerf {ef : Eff} {v e2 : Expr} {σ : Store} :
      IsVal v → Step (.letIn (.perform ef v) e2, σ) (.perform ef v, σ)
  | sIfStep {c c' t f : Expr} {σ σ' : Store} :
      Step (c, σ) (c', σ') → Step (.ifElse c t f, σ) (.ifElse c' t f, σ')
  | sIfTrue {t f : Expr} {σ : Store} :
      Step (.ifElse (.vBool true) t f, σ) (t, σ)
  | sIfFalse {t f : Expr} {σ : Store} :
      Step (.ifElse (.vBool false) t f, σ) (f, σ)
  | sIfPerf {ef : Eff} {v t f : Expr} {σ : Store} :
      IsVal v → Step (.ifElse (.perform ef v) t f, σ) (.perform ef v, σ)
  | sAllocStep {l : Sec} {e e' : Expr} {σ σ' : Store} :
      Step (e, σ) (e', σ') → Step (.alloc l e, σ) (.alloc l e', σ')
  | sAllocVal {l : Sec} {n : Int} {σ : Store} :
      Step (.alloc l (.vInt n), σ) (.vLoc σ.length, σ ++ [(l, n)])
  | sAllocPerf {l : Sec} {ef : Eff} {v : Expr} {σ : Store} :
      IsVal v → Step (.alloc l (.perform ef v), σ) (.perform ef v, σ)
  | sDerefStep {e e' : Expr} {σ σ' : Store} :
      Step (e, σ) (e', σ') → Step (.deref e, σ) (.deref e', σ')
  | sDerefVal {idx : Nat} {l : Sec} {n : Int} {σ : Store} :
      σ[idx]? = some (l, n) → Step (.deref (.vLoc idx), σ) (.vInt n, σ)
  | sDerefPerf {ef : Eff} {v : Expr} {σ : Store} :
      IsVal v → Step (.deref (.perform ef v), σ) (.perform ef v, σ)
  | sAssignStep1 {e1 e1' e2 : Expr} {σ σ' : Store} :
      Step (e1, σ) (e1', σ') → Step (.assign e1 e2, σ) (.assign e1' e2, σ')
  | sAssignStep2 {v1 e2 e2' : Expr} {σ σ' : Store} :
      IsVal v1 → Step (e2, σ) (e2', σ') → Step (.assign v1 e2, σ) (.assign v1 e2', σ')
  | sAssignVal {σ : Store} {idx : Nat} {l : Sec} {old n : Int} :
      σ[idx]? = some (l, old) →
      Step (.assign (.vLoc idx) (.vInt n), σ) (.vUnit, σ.set idx (l, n))
  | sAssignPerf1 {ef : Eff} {v e2 : Expr} {σ : Store} :
      IsVal v → Step (.assign (.perform ef v) e2, σ) (.perform ef v, σ)
  | sAssignPerf2 {ef : Eff} {v1 v : Expr} {σ : Store} :
      IsVal v1 → IsVal v → Step (.assign v1 (.perform ef v), σ) (.perform ef v, σ)
  | sPerfStep {ef : Eff} {e e' : Expr} {σ σ' : Store} :
      Step (e, σ) (e', σ') → Step (.perform ef e, σ) (.perform ef e', σ')
  | sPerfPerf {ef ef' : Eff} {v : Expr} {σ : Store} :
      IsVal v → Step (.perform ef (.perform ef' v), σ) (.perform ef' v, σ)
  | sHandleStep {ef : Eff} {e_body e_body' e_handler : Expr} {σ σ' : Store} :
      Step (e_body, σ) (e_body', σ') →
      Step (.handle ef e_body e_handler, σ) (.handle ef e_body' e_handler, σ')
  | sHandleVal {ef : Eff} {v e_handler : Expr} {σ : Store} :
      IsVal v → Step (.handle ef v e_handler, σ) (v, σ)
  | sHandleCatch {ef : Eff} {v e_handler : Expr} {σ : Store} :
      IsVal v → Step (.handle ef (.perform ef v) e_handler, σ) (.app e_handler v, σ)
  | sHandlePass {v : Expr} {ef' ef : Eff} {e_handler : Expr} {σ : Store} :
      IsVal v → ef' ≠ ef →
      Step (.handle ef (.perform ef' v) e_handler, σ) (.perform ef' v, σ)

inductive StepStar : (Expr × Store) → (Expr × Store) → Prop where
  | refl (s : Expr × Store) : StepStar s s
  | step {s1 s2 s3 : Expr × Store} : Step s1 s2 → StepStar s2 s3 → StepStar s1 s3

/-! ## 4. Unified Typing Judgment -/

inductive HasType : Ctx → StoreTy → Sec → Expr → Ty → EffRow → Prop where
  | tUnit {Γ St pc E} :
      HasType Γ St pc .vUnit .unit E
  | tInt {Γ St pc l n E} :
      HasType Γ St pc (.vInt n) (.int l) E
  | tBool {Γ St pc l b E} :
      HasType Γ St pc (.vBool b) (.bool l) E
  | tLoc {Γ St pc l idx E} :
      St[idx]? = some l → HasType Γ St pc (.vLoc idx) (.ref l) E
  | tLam {Γ St pc argTy retTy body eff E} :
      HasType (argTy :: Γ) St .high body retTy eff →
      HasType Γ St pc (.vLam argTy body) (.fn argTy retTy eff) E
  | tVar {Γ St pc x T E} :
      Γ[x]? = some T → HasType Γ St pc (.var x) T E
  | tApp {Γ St pc e1 e2 argTy retTy eff E} :
      HasType Γ St pc e1 (.fn argTy retTy eff) E →
      HasType Γ St pc e2 argTy E →
      EffSub eff E →
      HasType Γ St pc (.app e1 e2) retTy E
  | tLet {Γ St pc e1 e2 T1 T2 E} :
      HasType Γ St pc e1 T1 E →
      HasType (T1 :: Γ) St pc e2 T2 E →
      HasType Γ St pc (.letIn e1 e2) T2 E
  | tIf {Γ St pc l c t f T E} :
      HasType Γ St pc c (.bool l) E →
      HasType Γ St (Sec.join pc l) t T E →
      HasType Γ St (Sec.join pc l) f T E →
      HasType Γ St pc (.ifElse c t f) T E
  | tAlloc {Γ St pc l l' e E} :
      HasType Γ St pc e (.int l') E →
      Sec.le pc l →
      Sec.le l' l →
      HasType Γ St pc (.alloc l e) (.ref l) E
  | tDeref {Γ St pc l e E} :
      HasType Γ St pc e (.ref l) E →
      HasType Γ St pc (.deref e) (.int l) E
  | tAssign {Γ St pc l l' e1 e2 E} :
      HasType Γ St pc e1 (.ref l) E →
      HasType Γ St pc e2 (.int l') E →
      Sec.le pc l →
      Sec.le l' l →
      HasType Γ St pc (.assign e1 e2) .unit E
  | tPerform {Γ St pc l ef e T E} :
      HasType Γ St pc e (.int l) E →
      ef ∈ E →
      HasType Γ St pc (.perform ef e) T E
  | tHandle {Γ St pc e_body T ef E e_handler eff_h} :
      HasType Γ St pc e_body T (ef :: E) →
      HasType Γ St pc e_handler (.fn (.int .high) T eff_h) E →
      EffSub eff_h E →
      HasType Γ St pc (.handle ef e_body e_handler) T E

/-! ## 5. Structural Weakening, Renaming, Substitution, and Store Lemmas -/

theorem hasType_val_pc_eff_any {Γ : Ctx} {St : StoreTy} {pc pc' : Sec} {v : Expr} {T : Ty}
    {E E' : EffRow} (hv : IsVal v) (h : HasType Γ St pc v T E) :
    HasType Γ St pc' v T E' := by
  cases hv <;> cases h <;> constructor <;> assumption

theorem hasType_pc_antimono {Γ : Ctx} {St : StoreTy} {pc pc' : Sec} {e : Expr} {T : Ty}
    {E : EffRow} (h : HasType Γ St pc' e T E) (hle : Sec.le pc pc') :
    HasType Γ St pc e T E := by
  induction h generalizing pc with
  | tUnit | tInt | tBool | tLoc _ | tLam _ | tVar _ => constructor <;> assumption
  | tApp _ _ hsub ih1 ih2 => exact .tApp (ih1 hle) (ih2 hle) hsub
  | tLet _ _ ih1 ih2 => exact .tLet (ih1 hle) (ih2 hle)
  | tIf _ _ _ ihc iht ihf =>
    exact .tIf (ihc hle) (iht (Sec.join_mono_left _ hle)) (ihf (Sec.join_mono_left _ hle))
  | tAlloc _ hpc hl' ih => exact .tAlloc (ih hle) (Sec.le_trans hle hpc) hl'
  | tDeref _ ih => exact .tDeref (ih hle)
  | tAssign _ _ hpc hl' ih1 ih2 => exact .tAssign (ih1 hle) (ih2 hle) (Sec.le_trans hle hpc) hl'
  | tPerform _ hef ih => exact .tPerform (ih hle) hef
  | tHandle _ _ hsub ihb ihh => exact .tHandle (ihb hle) (ihh hle) hsub

theorem hasType_eff_weaken {Γ : Ctx} {St : StoreTy} {pc : Sec} {e : Expr} {T : Ty}
    {E1 E2 : EffRow} (h : HasType Γ St pc e T E1) (hsub : EffSub E1 E2) :
    HasType Γ St pc e T E2 := by
  induction h generalizing E2 with
  | tUnit | tInt | tBool | tLoc _ | tLam _ | tVar _ => constructor <;> assumption
  | tApp _ _ hsub' ih1 ih2 => exact .tApp (ih1 hsub) (ih2 hsub) (effSub_trans hsub' hsub)
  | tLet _ _ ih1 ih2 => exact .tLet (ih1 hsub) (ih2 hsub)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hsub) (iht hsub) (ihf hsub)
  | tAlloc _ hpc hl' ih => exact .tAlloc (ih hsub) hpc hl'
  | tDeref _ ih => exact .tDeref (ih hsub)
  | tAssign _ _ hpc hl' ih1 ih2 => exact .tAssign (ih1 hsub) (ih2 hsub) hpc hl'
  | tPerform _ hef ih => exact .tPerform (ih hsub) (hsub _ hef)
  | tHandle _ _ hsub' ihb ihh =>
    exact .tHandle (ihb (effSub_cons hsub)) (ihh hsub) (effSub_trans hsub' hsub)

theorem hasType_store_weaken {Γ : Ctx} {St St' : StoreTy} {pc : Sec} {e : Expr} {T : Ty}
    {E : EffRow} (h : HasType Γ St pc e T E) (hext : StoreExt St St') :
    HasType Γ St' pc e T E := by
  induction h with
  | tUnit | tInt | tBool | tVar _ => constructor <;> assumption
  | tLoc hidx => exact .tLoc (hext _ _ hidx)
  | tLam _ ih => exact .tLam (ih hext)
  | tApp _ _ hsub ih1 ih2 => exact .tApp (ih1 hext) (ih2 hext) hsub
  | tLet _ _ ih1 ih2 => exact .tLet (ih1 hext) (ih2 hext)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hext) (iht hext) (ihf hext)
  | tAlloc _ hpc hl' ih => exact .tAlloc (ih hext) hpc hl'
  | tDeref _ ih => exact .tDeref (ih hext)
  | tAssign _ _ hpc hl' ih1 ih2 => exact .tAssign (ih1 hext) (ih2 hext) hpc hl'
  | tPerform _ hef ih => exact .tPerform (ih hext) hef
  | tHandle _ _ hsub ihb ihh => exact .tHandle (ihb hext) (ihh hext) hsub

theorem hasType_rename {Γ Γ' : Ctx} {St : StoreTy} {pc : Sec} {e : Expr} {T : Ty} {E : EffRow}
    {ρ : Nat → Nat} (h : HasType Γ St pc e T E)
    (hρ : ∀ x T', Γ[x]? = some T' → Γ'[ρ x]? = some T') :
    HasType Γ' St pc (rename ρ e) T E := by
  induction h generalizing Γ' ρ with
  | tUnit | tInt | tBool | tLoc _ => constructor <;> assumption
  | tLam _ ih =>
    exact .tLam (ih fun
      | 0, _, hx => hx
      | _ + 1, _, hx => hρ _ _ hx)
  | tVar hx => exact .tVar (hρ _ _ hx)
  | tApp _ _ hsub ih1 ih2 => exact .tApp (ih1 hρ) (ih2 hρ) hsub
  | tLet _ _ ih1 ih2 =>
    exact .tLet (ih1 hρ) (ih2 fun
      | 0, _, hx => hx
      | _ + 1, _, hx => hρ _ _ hx)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hρ) (iht hρ) (ihf hρ)
  | tAlloc _ hpc hl' ih => exact .tAlloc (ih hρ) hpc hl'
  | tDeref _ ih => exact .tDeref (ih hρ)
  | tAssign _ _ hpc hl' ih1 ih2 => exact .tAssign (ih1 hρ) (ih2 hρ) hpc hl'
  | tPerform _ hef ih => exact .tPerform (ih hρ) hef
  | tHandle _ _ hsub ihb ihh => exact .tHandle (ihb hρ) (ihh hρ) hsub

theorem hasType_subst {Γ Γ' : Ctx} {St : StoreTy} {pc : Sec} {e : Expr} {T : Ty} {E : EffRow}
    {σ : Nat → Expr} (h : HasType Γ St pc e T E)
    (hσ : ∀ x T', Γ[x]? = some T' → ∀ pc' E', HasType Γ' St pc' (σ x) T' E') :
    HasType Γ' St pc (subst σ e) T E := by
  induction h generalizing Γ' σ with
  | tUnit | tInt | tBool | tLoc _ => constructor <;> assumption
  | tLam _ ih =>
    exact .tLam (ih fun
      | 0, _, hx, _, _ => .tVar hx
      | n + 1, _, hx, pc', E' => hasType_rename (hσ n _ hx pc' E') fun _ _ h => h)
  | tVar hx => exact hσ _ _ hx _ _
  | tApp _ _ hsub ih1 ih2 => exact .tApp (ih1 hσ) (ih2 hσ) hsub
  | tLet _ _ ih1 ih2 =>
    exact .tLet (ih1 hσ) (ih2 fun
      | 0, _, hx, _, _ => .tVar hx
      | n + 1, _, hx, pc', E' => hasType_rename (hσ n _ hx pc' E') fun _ _ h => h)
  | tIf _ _ _ ihc iht ihf => exact .tIf (ihc hσ) (iht hσ) (ihf hσ)
  | tAlloc _ hpc hl' ih => exact .tAlloc (ih hσ) hpc hl'
  | tDeref _ ih => exact .tDeref (ih hσ)
  | tAssign _ _ hpc hl' ih1 ih2 => exact .tAssign (ih1 hσ) (ih2 hσ) hpc hl'
  | tPerform _ hef ih => exact .tPerform (ih hσ) hef
  | tHandle _ _ hsub ihb ihh => exact .tHandle (ihb hσ) (ihh hσ) hsub

theorem hasType_subst0 {Γ : Ctx} {St : StoreTy} {pc : Sec} {e v : Expr} {T1 T2 : Ty}
    {E : EffRow} (he : HasType (T1 :: Γ) St pc e T2 E) (hv : IsVal v)
    (htv : HasType Γ St pc v T1 E) : HasType Γ St pc (subst0 v e) T2 E :=
  hasType_subst he fun
    | 0, _, hx, _, _ => by
      simp only [List.getElem?_cons_zero, Option.some.injEq] at hx
      subst hx
      exact hasType_val_pc_eff_any hv htv
    | _ + 1, _, hx, _, _ => .tVar hx

theorem storeWellTyped_length {St : StoreTy} {σ : Store} (hs : StoreWellTyped St σ) :
    σ.length = St.length := by
  simpa [List.length_map] using congrArg List.length hs

theorem storeWellTyped_lookup {St : StoreTy} {σ : Store} {idx : Nat} {l : Sec}
    (hs : StoreWellTyped St σ) (hidx : St[idx]? = some l) :
    idx < σ.length ∧ ∃ n, σ[idx]? = some (l, n) := by
  have hmap : (σ.map Prod.fst)[idx]? = some l := by
    rw [hs]
    exact hidx
  rw [List.getElem?_map] at hmap
  cases hget : σ[idx]? with
  | none => simp [hget] at hmap
  | some p =>
    rw [hget] at hmap
    simp only [Option.map_some, Option.some.injEq] at hmap
    cases p
    simp only at hmap
    subst hmap
    exact ⟨getElem?_eq_some_lt hget, _, rfl⟩

theorem storeWellTyped_alloc {St : StoreTy} {σ : Store} (hs : StoreWellTyped St σ)
    (l : Sec) (n : Int) : StoreWellTyped (St ++ [l]) (σ ++ [(l, n)]) := by
  unfold StoreWellTyped at *
  simp [List.map_append, hs]

theorem storeWellTyped_set {St : StoreTy} {σ : Store} {idx : Nat} {l : Sec} {old n : Int}
    (hs : StoreWellTyped St σ) (hget : σ[idx]? = some (l, old)) :
    StoreWellTyped St (σ.set idx (l, n)) := by
  unfold StoreWellTyped at *
  rw [List.map_set, hs]
  have hlt : idx < St.length := by
    rw [← storeWellTyped_length hs]
    exact getElem?_eq_some_lt hget
  have hSt : St[idx]? = some l := by
    rw [← hs, List.getElem?_map, hget]
    rfl
  apply List.ext_getElem?
  intro i
  by_cases hi : i = idx
  · subst hi
    rw [List.getElem?_set_self hlt, hSt]
  · rw [List.getElem?_set_ne (Ne.symm hi)]

theorem lowCellsPreserved_alloc_high (σ : Store) (n : Int) :
    LowCellsPreserved σ (σ ++ [(.high, n)]) := by
  intro idx m
  by_cases hlt : idx < σ.length
  · rw [List.getElem?_append_left hlt]
  · rw [List.getElem?_eq_none (Nat.le_of_not_lt hlt)]
    rw [List.getElem?_append_right (Nat.le_of_not_lt hlt)]
    constructor
    · intro h
      cases h
    · intro h
      cases hdiff : idx - σ.length <;> simp [hdiff] at h

theorem lowCellsPreserved_set_high {σ : Store} {idx0 : Nat} {old n : Int}
    (hget : σ[idx0]? = some (.high, old)) :
    LowCellsPreserved σ (σ.set idx0 (.high, n)) := by
  intro idx m
  by_cases hi : idx = idx0
  · subst hi
    rw [hget, List.getElem?_set_self (getElem?_eq_some_lt hget)]
    constructor <;> intro h <;> cases h
  · rw [List.getElem?_set_ne (Ne.symm hi)]

theorem canonical_int {St : StoreTy} {pc : Sec} {v : Expr} {l : Sec} {E : EffRow}
    (hv : IsVal v) (h : HasType [] St pc v (.int l) E) : ∃ n, v = .vInt n := by
  cases hv <;> cases h
  exact ⟨_, rfl⟩

theorem canonical_bool {St : StoreTy} {pc : Sec} {v : Expr} {l : Sec} {E : EffRow}
    (hv : IsVal v) (h : HasType [] St pc v (.bool l) E) : ∃ b, v = .vBool b := by
  cases hv <;> cases h
  exact ⟨_, rfl⟩

theorem canonical_ref {St : StoreTy} {pc : Sec} {v : Expr} {l : Sec} {E : EffRow}
    (hv : IsVal v) (h : HasType [] St pc v (.ref l) E) :
    ∃ idx, v = .vLoc idx ∧ St[idx]? = some l := by
  cases hv <;> cases h
  exact ⟨_, rfl, ‹_›⟩

theorem canonical_fn {St : StoreTy} {pc : Sec} {v : Expr} {argTy retTy : Ty} {eff E : EffRow}
    (hv : IsVal v) (h : HasType [] St pc v (.fn argTy retTy eff) E) :
    ∃ body, v = .vLam argTy body ∧ HasType [argTy] St .high body retTy eff := by
  cases hv <;> cases h
  exact ⟨_, rfl, ‹_›⟩

/-! ## 6. Joint Cross-Feature Soundness Theorems -/

/-- Values never take a step. -/
theorem joint_value_irreducible {v e' : Expr} {σ σ' : Store}
    (hv : IsVal v) (hstep : Step (v, σ) (e', σ')) : False := by
  cases hv <;> cases hstep

/-- Unified subject reduction preserving typing, store extension, PC confinement, and effect row. -/
theorem joint_preservation {St : StoreTy} {pc : Sec} {e e' : Expr} {T : Ty} {E : EffRow}
    {σ σ' : Store} (ht : HasType [] St pc e T E) (hs : StoreWellTyped St σ)
    (hstep : Step (e, σ) (e', σ')) :
    ∃ St', StoreExt St St' ∧ StoreWellTyped St' σ' ∧ HasType [] St' pc e' T E ∧
      (pc = .high → LowCellsPreserved σ σ') := by
  generalize hs1 : (e, σ) = s1 at hstep
  generalize hs2 : (e', σ') = s2 at hstep
  induction hstep generalizing St pc T E e σ e' σ' with
  | sAppStep1 _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tApp h1 h2 hsub =>
      obtain ⟨St', he, hs', h1', hc⟩ := ih h1 hs rfl rfl
      exact ⟨St', he, hs', .tApp h1' (hasType_store_weaken h2 he) hsub, hc⟩
  | sAppStep2 _ _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tApp h1 h2 hsub =>
      obtain ⟨St', he, hs', h2', hc⟩ := ih h2 hs rfl rfl
      exact ⟨St', he, hs', .tApp (hasType_store_weaken h1 he) h2' hsub, hc⟩
  | sAppBeta hv2 =>
    cases hs1
    cases hs2
    cases ht with
    | tApp h1 h2 hsub =>
      cases h1 with
      | tLam hb =>
        exact ⟨St, storeExt_refl St, hs,
          hasType_subst0
            (hasType_eff_weaken (hasType_pc_antimono hb (Sec.le_high pc)) hsub) hv2 h2,
          fun _ => lowCellsPreserved_refl _⟩
  | sAppPerf1 _ =>
    cases hs1
    cases hs2
    cases ht with
    | tApp h _ _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sAppPerf2 _ _ =>
    cases hs1
    cases hs2
    cases ht with
    | tApp _ h _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sLetStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tLet h1 h2 =>
      obtain ⟨St', he, hs', h1', hc⟩ := ih h1 hs rfl rfl
      exact ⟨St', he, hs', .tLet h1' (hasType_store_weaken h2 he), hc⟩
  | sLetBeta hv1 =>
    cases hs1
    cases hs2
    cases ht with
    | tLet h1 h2 =>
      exact ⟨St, storeExt_refl St, hs, hasType_subst0 h2 hv1 h1,
        fun _ => lowCellsPreserved_refl _⟩
  | sLetPerf _ =>
    cases hs1
    cases hs2
    cases ht with
    | tLet h _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sIfStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tIf hc' ht' hf' =>
      obtain ⟨St', he, hs', hc'', hconf⟩ := ih hc' hs rfl rfl
      exact ⟨St', he, hs',
        .tIf hc'' (hasType_store_weaken ht' he) (hasType_store_weaken hf' he), hconf⟩
  | sIfTrue =>
    cases hs1
    cases hs2
    cases ht with
    | tIf _ htt _ =>
      exact ⟨St, storeExt_refl St, hs, hasType_pc_antimono htt (Sec.le_join_left pc _),
        fun _ => lowCellsPreserved_refl _⟩
  | sIfFalse =>
    cases hs1
    cases hs2
    cases ht with
    | tIf _ _ htf =>
      exact ⟨St, storeExt_refl St, hs, hasType_pc_antimono htf (Sec.le_join_left pc _),
        fun _ => lowCellsPreserved_refl _⟩
  | sIfPerf _ =>
    cases hs1
    cases hs2
    cases ht with
    | tIf h _ _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sAllocStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tAlloc hte hpc hl' =>
      obtain ⟨St', he, hs', hte', hc⟩ := ih hte hs rfl rfl
      exact ⟨St', he, hs', .tAlloc hte' hpc hl', hc⟩
  | @sAllocVal l n σ0 =>
    cases hs1
    cases hs2
    cases ht with
    | tAlloc _ hpc _ =>
      refine ⟨St ++ [l], storeExt_append St l, storeWellTyped_alloc hs l n, ?_, fun h => ?_⟩
      · apply HasType.tLoc
        rw [storeWellTyped_length hs]
        simp
      · subst h
        rw [Sec.high_le_iff.mp hpc]
        exact lowCellsPreserved_alloc_high σ0 n
  | sAllocPerf _ =>
    cases hs1
    cases hs2
    cases ht with
    | tAlloc h _ _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sDerefStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tDeref hte =>
      obtain ⟨St', he, hs', hte', hc⟩ := ih hte hs rfl rfl
      exact ⟨St', he, hs', .tDeref hte', hc⟩
  | sDerefVal _ =>
    cases hs1
    cases hs2
    cases ht with
    | tDeref _ =>
      exact ⟨St, storeExt_refl St, hs, .tInt, fun _ => lowCellsPreserved_refl _⟩
  | sDerefPerf _ =>
    cases hs1
    cases hs2
    cases ht with
    | tDeref h =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sAssignStep1 _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tAssign h1 h2 hpc hl' =>
      obtain ⟨St', he, hs', h1', hc⟩ := ih h1 hs rfl rfl
      exact ⟨St', he, hs', .tAssign h1' (hasType_store_weaken h2 he) hpc hl', hc⟩
  | sAssignStep2 _ _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tAssign h1 h2 hpc hl' =>
      obtain ⟨St', he, hs', h2', hc⟩ := ih h2 hs rfl rfl
      exact ⟨St', he, hs', .tAssign (hasType_store_weaken h1 he) h2' hpc hl', hc⟩
  | @sAssignVal _ _ l _ _ hget =>
    cases hs1
    cases hs2
    cases ht with
    | tAssign h1 _ hpc _ =>
      cases h1 with
      | tLoc hidx =>
        obtain ⟨_, _, hget'⟩ := storeWellTyped_lookup hs hidx
        rw [hget] at hget'
        cases hget'
        refine ⟨St, storeExt_refl St, storeWellTyped_set hs hget, .tUnit, fun h => ?_⟩
        subst h
        have hl : l = .high := Sec.high_le_iff.mp hpc
        subst hl
        exact lowCellsPreserved_set_high hget
  | sAssignPerf1 _ =>
    cases hs1
    cases hs2
    cases ht with
    | tAssign h _ _ _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sAssignPerf2 _ _ =>
    cases hs1
    cases hs2
    cases ht with
    | tAssign _ h _ _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sPerfStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tPerform hte hef =>
      obtain ⟨St', he, hs', hte', hc⟩ := ih hte hs rfl rfl
      exact ⟨St', he, hs', .tPerform hte' hef, hc⟩
  | sPerfPerf _ =>
    cases hs1
    cases hs2
    cases ht with
    | tPerform h _ =>
      cases h with
      | tPerform ha he =>
        exact ⟨St, storeExt_refl St, hs, .tPerform ha he, fun _ => lowCellsPreserved_refl _⟩
  | sHandleStep _ ih =>
    cases hs1
    cases hs2
    cases ht with
    | tHandle htb hth hsub =>
      obtain ⟨St', he, hs', htb', hc⟩ := ih htb hs rfl rfl
      exact ⟨St', he, hs', .tHandle htb' (hasType_store_weaken hth he) hsub, hc⟩
  | sHandleVal hv =>
    cases hs1
    cases hs2
    cases ht with
    | tHandle htb _ _ =>
      exact ⟨St, storeExt_refl St, hs, hasType_val_pc_eff_any hv htb,
        fun _ => lowCellsPreserved_refl _⟩
  | sHandleCatch hv =>
    cases hs1
    cases hs2
    cases ht with
    | tHandle htb hth hsub =>
      cases htb with
      | tPerform ha _ =>
        obtain ⟨_, rfl⟩ := canonical_int hv ha
        exact ⟨St, storeExt_refl St, hs, .tApp hth .tInt hsub, fun _ => lowCellsPreserved_refl _⟩
  | @sHandlePass _ _ _ _ _ hv hne =>
    cases hs1
    cases hs2
    cases ht with
    | tHandle htb _ _ =>
      cases htb with
      | tPerform ha hef' =>
        exact ⟨St, storeExt_refl St, hs,
          .tPerform (hasType_val_pc_eff_any hv ha) ((List.mem_cons.mp hef').resolve_left hne),
          fun _ => lowCellsPreserved_refl _⟩

/-- Multi-step preservation. -/
theorem joint_preservation_star {St : StoreTy} {pc : Sec} {e e' : Expr} {T : Ty} {E : EffRow}
    {σ σ' : Store} (ht : HasType [] St pc e T E) (hs : StoreWellTyped St σ)
    (hsteps : StepStar (e, σ) (e', σ')) :
    ∃ St', StoreExt St St' ∧ StoreWellTyped St' σ' ∧ HasType [] St' pc e' T E ∧
      (pc = .high → LowCellsPreserved σ σ') := by
  generalize hs1 : (e, σ) = s1 at hsteps
  generalize hs2 : (e', σ') = s2 at hsteps
  induction hsteps generalizing St e σ with
  | refl =>
    rw [← hs1] at hs2
    cases hs2
    exact ⟨St, storeExt_refl St, hs, ht, fun _ => lowCellsPreserved_refl _⟩
  | @step _ s2 _ hstep _ ih =>
    subst hs1
    cases s2 with
    | mk _ _ =>
      obtain ⟨St2, he12, hs2', ht2, hc12⟩ := joint_preservation ht hs hstep
      obtain ⟨St3, he23, hs3', ht3, hc23⟩ := ih ht2 hs2' rfl hs2
      exact ⟨St3, storeExt_trans he12 he23, hs3', ht3,
        fun h => lowCellsPreserved_trans (hc12 h) (hc23 h)⟩

/-- Progress: every closed well-typed `(e, σ)` is a value, performs an effect in `E`, or steps. -/
theorem joint_progress {St : StoreTy} {pc : Sec} {e : Expr} {T : Ty} {E : EffRow} {σ : Store}
    (ht : HasType [] St pc e T E) (hs : StoreWellTyped St σ) :
    IsVal e ∨ (∃ ef v, e = .perform ef v ∧ IsVal v ∧ ef ∈ E) ∨
    (∃ e' σ', Step (e, σ) (e', σ')) := by
  generalize hΓ : ([] : Ctx) = Γ at ht
  induction ht with
  | tUnit | tInt | tBool | tLoc | tLam => exact Or.inl (by constructor)
  | tVar hx =>
    subst hΓ
    simp at hx
  | tApp ht1 ht2 _ ih1 ih2 =>
    subst hΓ
    rcases ih1 hs rfl with hv1 | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, h1⟩
    · rcases ih2 hs rfl with hv2 | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, h2⟩
      · obtain ⟨_, rfl, _⟩ := canonical_fn hv1 ht1
        exact Or.inr (Or.inr ⟨_, σ, .sAppBeta hv2⟩)
      · exact Or.inr (Or.inr ⟨_, σ, .sAppPerf2 hv1 hv⟩)
      · exact Or.inr (Or.inr ⟨_, _, .sAppStep2 hv1 h2⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sAppPerf1 hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sAppStep1 h1⟩)
  | tLet _ _ ih1 _ =>
    subst hΓ
    rcases ih1 hs rfl with hv1 | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, h1⟩
    · exact Or.inr (Or.inr ⟨_, σ, .sLetBeta hv1⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sLetPerf hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sLetStep h1⟩)
  | tIf htc _ _ ihc _ _ =>
    subst hΓ
    rcases ihc hs rfl with hvc | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, hc⟩
    · obtain ⟨b, rfl⟩ := canonical_bool hvc htc
      cases b <;>
        first
        | exact Or.inr (Or.inr ⟨_, σ, .sIfTrue⟩)
        | exact Or.inr (Or.inr ⟨_, σ, .sIfFalse⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sIfPerf hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sIfStep hc⟩)
  | tAlloc hte _ _ ihe =>
    subst hΓ
    rcases ihe hs rfl with hve | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, he⟩
    · obtain ⟨_, rfl⟩ := canonical_int hve hte
      exact Or.inr (Or.inr ⟨_, _, .sAllocVal⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sAllocPerf hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sAllocStep he⟩)
  | tDeref hte ihe =>
    subst hΓ
    rcases ihe hs rfl with hve | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, he⟩
    · obtain ⟨_, rfl, hidx⟩ := canonical_ref hve hte
      obtain ⟨_, _, hget⟩ := storeWellTyped_lookup hs hidx
      exact Or.inr (Or.inr ⟨_, σ, .sDerefVal hget⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sDerefPerf hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sDerefStep he⟩)
  | tAssign ht1 ht2 _ _ ih1 ih2 =>
    subst hΓ
    rcases ih1 hs rfl with hv1 | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, h1⟩
    · rcases ih2 hs rfl with hv2 | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, h2⟩
      · obtain ⟨_, rfl, hidx⟩ := canonical_ref hv1 ht1
        obtain ⟨_, rfl⟩ := canonical_int hv2 ht2
        obtain ⟨_, _, hget⟩ := storeWellTyped_lookup hs hidx
        exact Or.inr (Or.inr ⟨_, _, .sAssignVal hget⟩)
      · exact Or.inr (Or.inr ⟨_, σ, .sAssignPerf2 hv1 hv⟩)
      · exact Or.inr (Or.inr ⟨_, _, .sAssignStep2 hv1 h2⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sAssignPerf1 hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sAssignStep1 h1⟩)
  | tPerform _ hef ihe =>
    subst hΓ
    rcases ihe hs rfl with hve | ⟨_, _, rfl, hv, _⟩ | ⟨_, _, he⟩
    · exact Or.inr (Or.inl ⟨_, _, rfl, hve, hef⟩)
    · exact Or.inr (Or.inr ⟨_, σ, .sPerfPerf hv⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sPerfStep he⟩)
  | @tHandle _ _ _ _ _ ef _ _ _ _ _ _ ihb _ =>
    subst hΓ
    rcases ihb hs rfl with hvb | ⟨ef', _, rfl, hv, _⟩ | ⟨_, _, hb⟩
    · exact Or.inr (Or.inr ⟨_, σ, .sHandleVal hvb⟩)
    · by_cases heq : ef' = ef
      · subst heq
        exact Or.inr (Or.inr ⟨_, σ, .sHandleCatch hv⟩)
      · exact Or.inr (Or.inr ⟨_, σ, .sHandlePass hv heq⟩)
    · exact Or.inr (Or.inr ⟨_, _, .sHandleStep hb⟩)

/-- Heap safety: every well-typed `deref`/`assign` hits an in-bounds cell with matching label. -/
theorem joint_heap_safety {St : StoreTy} {pc : Sec} {σ : Store} (hs : StoreWellTyped St σ) :
    (∀ idx l E, HasType [] St pc (.deref (.vLoc idx)) (.int l) E →
      idx < σ.length ∧ ∃ n, σ[idx]? = some (l, n)) ∧
    (∀ idx l v E, HasType [] St pc (.assign (.vLoc idx) v) .unit E →
      HasType [] St pc (.vLoc idx) (.ref l) E →
      idx < σ.length ∧ Sec.le pc l ∧ ∃ old, σ[idx]? = some (l, old)) := by
  refine ⟨fun _ _ _ ht => ?_, fun _ _ _ _ ht hloc => ?_⟩
  · cases ht with
    | tDeref h =>
      cases h with
      | tLoc hidx => exact storeWellTyped_lookup hs hidx
  · cases ht with
    | tAssign h' _ hpc _ =>
      cases hloc with
      | tLoc hidx =>
        cases h' with
        | tLoc hidx' =>
          rw [hidx] at hidx'
          cases hidx'
          obtain ⟨hlt, old, hget⟩ := storeWellTyped_lookup hs hidx
          exact ⟨hlt, hpc, old, hget⟩

/-- PC confinement: under `pc = .high`, any single step preserves all `.low` heap cells. -/
theorem joint_pc_confinement {St : StoreTy} {e e' : Expr} {T : Ty} {E : EffRow} {σ σ' : Store}
    (ht : HasType [] St .high e T E) (hs : StoreWellTyped St σ) (hstep : Step (e, σ) (e', σ')) :
    LowCellsPreserved σ σ' :=
  (joint_preservation ht hs hstep).elim fun _ ⟨_, _, _, hconf⟩ => hconf rfl

/-- Pure effect isolation: if `E = []`, no `perform` is reachable in zero or more steps. -/
theorem joint_pure_effect_isolation {St : StoreTy} {pc : Sec} {e e' : Expr} {T : Ty}
    {σ σ' : Store} (ht : HasType [] St pc e T []) (hs : StoreWellTyped St σ)
    (hsteps : StepStar (e, σ) (e', σ')) : ∀ ef arg, e' ≠ .perform ef arg := by
  obtain ⟨_, _, _, ht', _⟩ := joint_preservation_star ht hs hsteps
  intro _ _ heq
  subst heq
  cases ht' with
  | tPerform _ hef => cases hef

/-- Grand unified multi-step soundness combining preservation, progress, PC confinement,
    and pure effect isolation. -/
theorem joint_type_soundness {St : StoreTy} {pc : Sec} {e e' : Expr} {T : Ty} {E : EffRow}
    {σ σ' : Store} (ht : HasType [] St pc e T E) (hs : StoreWellTyped St σ)
    (hsteps : StepStar (e, σ) (e', σ')) :
    (IsVal e' ∨ (∃ ef v, e' = .perform ef v ∧ IsVal v ∧ ef ∈ E) ∨
      (∃ e'' σ'', Step (e', σ') (e'', σ''))) ∧
    (pc = .high → LowCellsPreserved σ σ') ∧
    (E = [] → ∀ ef arg, e' ≠ .perform ef arg) := by
  obtain ⟨_, _, hs', ht', hconf⟩ := joint_preservation_star ht hs hsteps
  refine ⟨joint_progress ht' hs', hconf, fun hE => ?_⟩
  subst hE
  exact joint_pure_effect_isolation ht hs hsteps

/-! ## 7. Concrete Cross-Feature Witness -/

def crossFeatureExample : Expr :=
  .handle .io
    (.letIn (.alloc .high (.vInt 10))
      (.ifElse (.vBool true) (.perform .io (.deref (.var 0))) (.deref (.var 0))))
    (.vLam (.int .high) (.var 0))

theorem crossFeatureExample_wellTyped :
    HasType [] [] .low crossFeatureExample (.int .high) [] :=
  .tHandle (eff_h := [])
    (.tLet (.tAlloc .tInt trivial (Sec.le_refl .high))
      (.tIf (l := .high) .tBool
        (.tPerform (l := .high) (.tDeref (.tVar rfl)) (List.Mem.head _))
        (.tDeref (.tVar rfl))))
    (.tLam (.tVar rfl)) (effSub_refl [])

end Gift13
