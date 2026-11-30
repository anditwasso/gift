-- File: Gift/V1/AdjointEffectCalculus.lean
-- Proof Tier: Level 1 (Abstract Meta-Theory; zero sorry, zero custom axioms)
set_option autoImplicit false

namespace Gift.AdjointEffectCalculus

inductive AdjTier where
  | iso
  | adj
  | irrev
  deriving DecidableEq, Repr

namespace AdjTier

def join : AdjTier → AdjTier → AdjTier
  | .irrev, _ => .irrev
  | _, .irrev => .irrev
  | .adj, _ => .adj
  | _, .adj => .adj
  | .iso, .iso => .iso

def le : AdjTier → AdjTier → Prop
  | .iso, _ => True
  | .adj, .adj => True
  | .adj, .irrev => True
  | .irrev, .irrev => True
  | _, _ => False

def Cancelable (t : AdjTier) : Prop := le t .adj

theorem join_assoc (a b c : AdjTier) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem join_comm (a b : AdjTier) : join a b = join b a := by
  cases a <;> cases b <;> rfl

theorem irrev_not_cancelable : ¬ Cancelable .irrev := by intro h; exact h

theorem cancelable_join_iff (a b : AdjTier) :
    Cancelable (join a b) ↔ Cancelable a ∧ Cancelable b := by
  cases a <;> cases b <;> simp [Cancelable, join, le]

end AdjTier

structure ConservationEquiv (State : Type) where
  rel : State → State → Prop
  refl : ∀ s, rel s s
  symm : ∀ {s₁ s₂}, rel s₁ s₂ → rel s₂ s₁
  trans : ∀ {s₁ s₂ s₃}, rel s₁ s₂ → rel s₂ s₃ → rel s₁ s₃

structure AdjointStep (State : Type) where
  tier : AdjTier
  fwd : State → State
  adj : Option (State → State)

def WellFormedStep {State : Type} (eqv : ConservationEquiv State) (step : AdjointStep State) : Prop :=
  match step.tier with
  | .iso =>
      ∃ g, step.adj = some g ∧ (∀ s, g (step.fwd s) = s) ∧ (∀ s, g (g s) = g s) ∧
        (∀ {s₁ s₂}, eqv.rel s₁ s₂ → eqv.rel (g s₁) (g s₂))
  | .adj =>
      ∃ g, step.adj = some g ∧ (∀ s, eqv.rel (g (step.fwd s)) s) ∧ (∀ s, eqv.rel (g (g s)) (g s)) ∧
        (∀ {s₁ s₂}, eqv.rel s₁ s₂ → eqv.rel (g s₁) (g s₂))
  | .irrev => step.adj = none

def traceTier {State : Type} : List (AdjointStep State) → AdjTier
  | [] => .iso
  | s :: rest => AdjTier.join s.tier (traceTier rest)

def CanEnterCancelScope {State : Type} (tr : List (AdjointStep State)) : Prop :=
  AdjTier.Cancelable (traceTier tr)

def runForward {State : Type} : List (AdjointStep State) → State → State
  | [], σ => σ
  | s :: rest, σ => runForward rest (s.fwd σ)

def iterSucc {State : Type} (g : State → State) : Nat → State → State
  | 0, σ => g σ
  | n + 1, σ => g (iterSucc g n σ)

def applyAdjStep {State : Type} (step : AdjointStep State) (retries : Nat) (σ : State) : Option State :=
  match step.adj with
  | some g => some (iterSucc g retries σ)
  | none => none

def unwindWithRetries {State : Type} : List (AdjointStep State) → List Nat → State → Option State
  | [], _, σ => some σ
  | s :: rest, r :: rs, σ =>
      match unwindWithRetries rest rs σ with
      | some σ' => applyAdjStep s r σ'
      | none => none
  | s :: rest, [], σ =>
      match unwindWithRetries rest [] σ with
      | some σ' => applyAdjStep s 0 σ'
      | none => none

def unwind {State : Type} (tr : List (AdjointStep State)) (σ : State) : Option State :=
  unwindWithRetries tr [] σ

inductive ExitPath where
  | earlyAbort
  | timeoutCancel
  | crashRecover (retries : List Nat)

structure ExitOutcome (State : Type) where
  finalState : State
  remainingStack : List (AdjointStep State)

def pathRetries : ExitPath → List Nat
  | .earlyAbort => []
  | .timeoutCancel => []
  | .crashRecover rs => rs

def executeNonCommitExit {State : Type}
    (tr : List (AdjointStep State)) (path : ExitPath) (σ₀ : State) : Option (ExitOutcome State) :=
  match unwindWithRetries tr (pathRetries path) (runForward tr σ₀) with
  | some σ_final => some { finalState := σ_final, remainingStack := [] }
  | none => none

def AllWellFormed {State : Type} (eqv : ConservationEquiv State) : List (AdjointStep State) → Prop
  | [] => True
  | s :: rest => WellFormedStep eqv s ∧ AllWellFormed eqv rest

theorem contravariant_composition {State : Type}
    (t₁ t₂ : List (AdjointStep State)) (σ : State) :
    unwind (t₁ ++ t₂) σ = (unwind t₂ σ >>= unwind t₁) := by
  induction t₁ with
  | nil =>
      simp only [List.nil_append, unwind]
      cases unwindWithRetries t₂ [] σ <;> rfl
  | cons s rest ih =>
      simp only [List.cons_append, unwind, unwindWithRetries] at ih ⊢
      rw [ih]
      cases unwindWithRetries t₂ [] σ with
      | none => rfl
      | some σ₂ =>
          change (match unwindWithRetries rest [] σ₂ with | some σ' => applyAdjStep s 0 σ' | none => none) =
                 (match unwindWithRetries rest [] σ₂ with | some σ' => applyAdjStep s 0 σ' | none => none)
          rfl

theorem iterSucc_idempotent {State : Type} (eqv : ConservationEquiv State)
    (g : State → State)
    (hIdem : ∀ s, eqv.rel (g (g s)) (g s))
    (hCong : ∀ {s₁ s₂}, eqv.rel s₁ s₂ → eqv.rel (g s₁) (g s₂))
    (n : Nat) (σ : State) :
    eqv.rel (iterSucc g n σ) (g σ) := by
  induction n with
  | zero => exact eqv.refl (g σ)
  | succ k ih =>
      have h1 : eqv.rel (g (iterSucc g k σ)) (g (g σ)) := hCong ih
      exact eqv.trans h1 (hIdem σ)

theorem unwind_conserves {State : Type} (eqv : ConservationEquiv State)
    (tr : List (AdjointStep State)) (rs : List Nat) (σ₀ : State)
    (hCancel : CanEnterCancelScope tr)
    (hWf : AllWellFormed eqv tr) :
    ∃ σ_final, unwindWithRetries tr rs (runForward tr σ₀) = some σ_final ∧ eqv.rel σ_final σ₀ := by
  induction tr generalizing rs σ₀ with
  | nil => exact ⟨σ₀, rfl, eqv.refl σ₀⟩
  | cons s rest ih =>
      have hSplit : AdjTier.Cancelable s.tier ∧ CanEnterCancelScope rest := by
        simpa [CanEnterCancelScope, traceTier] using
          (AdjTier.cancelable_join_iff s.tier (traceTier rest)).mp hCancel
      rcases hWf with ⟨hWf_s, hWf_rest⟩
      have hStep :
          ∃ (r : Nat) (σ_mid : State),
            unwindWithRetries (s :: rest) rs (runForward (s :: rest) σ₀) = applyAdjStep s r σ_mid ∧
            eqv.rel σ_mid (s.fwd σ₀) := by
        cases rs with
        | nil =>
            rcases ih [] (s.fwd σ₀) hSplit.2 hWf_rest with ⟨σ_mid, hUnw, hEqMid⟩
            exact ⟨0, σ_mid, by simp [unwindWithRetries, runForward, hUnw], hEqMid⟩
        | cons h t =>
            rcases ih t (s.fwd σ₀) hSplit.2 hWf_rest with ⟨σ_mid, hUnw, hEqMid⟩
            exact ⟨h, σ_mid, by simp [unwindWithRetries, runForward, hUnw], hEqMid⟩
      rcases hStep with ⟨r, σ_mid, hUnwindStep, hEqMid⟩
      rw [hUnwindStep]
      cases hTier : s.tier with
      | irrev =>
          have : AdjTier.Cancelable .irrev := hTier ▸ hSplit.1
          exact False.elim (AdjTier.irrev_not_cancelable this)
      | iso =>
          simp only [WellFormedStep, hTier] at hWf_s
          rcases hWf_s with ⟨g, hAdj, hInv, hIdem, hCong⟩
          refine ⟨iterSucc g r σ_mid, ?_, ?_⟩
          · simp [applyAdjStep, hAdj]
          · have h1 := iterSucc_idempotent eqv g (fun x => by rw [hIdem x]; exact eqv.refl _) hCong r σ_mid
            have h2 := hCong hEqMid
            have h3 : eqv.rel (g (s.fwd σ₀)) σ₀ := by rw [hInv σ₀]; exact eqv.refl σ₀
            exact eqv.trans h1 (eqv.trans h2 h3)
      | adj =>
          simp only [WellFormedStep, hTier] at hWf_s
          rcases hWf_s with ⟨g, hAdj, hInv, hIdem, hCong⟩
          refine ⟨iterSucc g r σ_mid, ?_, ?_⟩
          · simp [applyAdjStep, hAdj]
          · have h1 := iterSucc_idempotent eqv g hIdem hCong r σ_mid
            have h2 := hCong hEqMid
            exact eqv.trans h1 (eqv.trans h2 (hInv σ₀))

theorem non_bypassable_adjoint_conservation {State : Type} (eqv : ConservationEquiv State)
    (tr : List (AdjointStep State)) (path : ExitPath) (σ₀ : State)
    (hCancel : CanEnterCancelScope tr)
    (hWf : AllWellFormed eqv tr) :
    ∃ out, executeNonCommitExit tr path σ₀ = some out ∧
      out.remainingStack = [] ∧ eqv.rel out.finalState σ₀ := by
  rcases unwind_conserves eqv tr (pathRetries path) σ₀ hCancel hWf with ⟨σ_final, hUnw, hEq⟩
  refine ⟨{ finalState := σ_final, remainingStack := [] }, ?_, rfl, hEq⟩
  simp [executeNonCommitExit, hUnw]

theorem irrev_blocks_cancel_scope {State : Type}
    (pre post : List (AdjointStep State)) (s : AdjointStep State)
    (hIrrev : s.tier = .irrev) : ¬ CanEnterCancelScope (pre ++ s :: post) := by
  intro hCancel
  induction pre with
  | nil =>
      have h := (AdjTier.cancelable_join_iff s.tier (traceTier post)).mp hCancel
      rw [hIrrev] at h
      exact AdjTier.irrev_not_cancelable h.1
  | cons p ps ih =>
      have h := (AdjTier.cancelable_join_iff p.tier (traceTier (ps ++ s :: post))).mp hCancel
      exact ih h.2

theorem bs08_bs09_unconstructible {State : Type}
    (tr : List (AdjointStep State)) (path : ExitPath) (σ₀ : State)
    (out : ExitOutcome State)
    (hExec : executeNonCommitExit tr path σ₀ = some out) :
    out.remainingStack ≠ [] → False := by
  intro hNonEmpty
  unfold executeNonCommitExit at hExec
  cases hU : unwindWithRetries tr (pathRetries path) (runForward tr σ₀) with
  | none => rw [hU] at hExec; cases hExec
  | some σ_final =>
      rw [hU] at hExec
      injection hExec with hEq
      rw [← hEq] at hNonEmpty
      exact hNonEmpty rfl

end Gift.AdjointEffectCalculus
