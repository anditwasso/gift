-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift 05: PersistedCps Crash-Recovery Weak Bisimulation, Idempotent Replay,
# E2 Transactional Outbox Invariant, and Saga Compensation Soundness (Doc 96)
-/

namespace Gift05

/-! ## Section 1: Durable Workflow State & WAL Recovery -/

abbrev StepId  := Nat
abbrev Pc      := Nat
abbrev Payload := Nat
abbrev EventId := Nat

structure DomainEvent where
  stepId  : StepId
  eventId : EventId
  payload : Payload
  deriving DecidableEq, Repr

structure DbEntry where
  stepId : StepId
  event  : DomainEvent
  deriving DecidableEq, Repr

structure OutboxEntry where
  stepId     : StepId
  event      : DomainEvent
  dispatched : Bool := false
  deriving DecidableEq, Repr

structure RamFrame where
  pc  : Pc
  acc : Payload
  deriving DecidableEq, Repr

structure StepRecord where
  stepId : StepId
  nextPc : Pc
  newAcc : Payload
  event  : DomainEvent
  deriving DecidableEq, Repr

structure DurableState where
  pc     : Pc
  wal    : List StepRecord
  ram    : Option RamFrame
  db     : List DbEntry
  outbox : List OutboxEntry
  deriving DecidableEq, Repr

def initRam : RamFrame := { pc := 0, acc := 0 }

def initState : DurableState :=
  { pc := 0, wal := [], ram := some initRam, db := [], outbox := [] }

def applyWalRecord (_ : RamFrame) (r : StepRecord) : RamFrame :=
  { pc := r.nextPc, acc := r.newAcc }

def replayWal (wal : List StepRecord) : RamFrame :=
  wal.foldl applyWalRecord initRam

theorem replayWal_append_singleton (wal : List StepRecord) (r : StepRecord) :
    replayWal (wal ++ [r]) = { pc := r.nextPc, acc := r.newAcc } := by
  simp [replayWal, applyWalRecord]

def RamSynced (s : DurableState) : Prop :=
  s.ram = some (replayWal s.wal) ∧ s.pc = (replayWal s.wal).pc

def crash (s : DurableState) : DurableState := { s with ram := none }

def recover (s : DurableState) : DurableState :=
  let frame := replayWal s.wal
  { s with pc := frame.pc, ram := some frame }

/-- Crashing and recovering restores the exact pre-crash durable checkpoint state. -/
theorem recover_after_crash_exact (s : DurableState) (hSync : RamSynced s) :
    recover (crash s) = s := by
  rcases hSync with ⟨hRam, hPc⟩
  cases s with
  | mk pc wal ram db outbox =>
    simp only [crash, recover] at *
    simp [hRam, hPc]

/-! ## Section 2: E2 Transactional Outbox Atomic Commit & Idempotent Replay -/

structure WorkflowStep where
  stepId   : StepId
  nextPc   : Pc
  newAcc   : Payload
  event    : DomainEvent
  hEventId : event.stepId = stepId
  deriving Repr

def stepCommitted (wal : List StepRecord) (sid : StepId) : Bool :=
  wal.any (fun r => r.stepId == sid)

def atomicCommit (s : DurableState) (step : WorkflowStep) : DurableState :=
  if stepCommitted s.wal step.stepId then s
  else
    { pc     := step.nextPc
      wal    := s.wal ++ [{ stepId := step.stepId, nextPc := step.nextPc, newAcc := step.newAcc, event := step.event }]
      ram    := some { pc := step.nextPc, acc := step.newAcc }
      db     := s.db ++ [{ stepId := step.stepId, event := step.event }]
      outbox := s.outbox ++ [{ stepId := step.stepId, event := step.event, dispatched := false }] }

theorem ramSynced_atomicCommit (s : DurableState) (step : WorkflowStep)
    (hSync : RamSynced s) : RamSynced (atomicCommit s step) := by
  unfold atomicCommit
  split
  · exact hSync
  · exact ⟨by simp [replayWal_append_singleton], by simp [replayWal_append_singleton]⟩

/-- Replaying an already-committed step `stepId` is a strict no-op on `db` and `outbox`. -/
theorem idempotent_replay (s : DurableState) (step : WorkflowStep)
    (hComm : stepCommitted s.wal step.stepId = true) :
    (atomicCommit s step).db = s.db ∧ (atomicCommit s step).outbox = s.outbox := by
  have hEq : atomicCommit s step = s := by simp [atomicCommit, hComm]
  exact ⟨congrArg DurableState.db hEq, congrArg DurableState.outbox hEq⟩

theorem stepCommitted_after_atomicCommit (s : DurableState) (step : WorkflowStep) :
    stepCommitted (atomicCommit s step).wal step.stepId = true := by
  unfold atomicCommit
  split
  · next h => exact h
  · simp [stepCommitted]

theorem idempotent_replay_after_commit (s : DurableState) (step step' : WorkflowStep)
    (hId : step'.stepId = step.stepId) :
    atomicCommit (atomicCommit s step) step' = atomicCommit s step := by
  have hComm : stepCommitted (atomicCommit s step).wal step'.stepId = true := by
    rw [hId]; exact stepCommitted_after_atomicCommit s step
  let s1 := atomicCommit s step
  change atomicCommit s1 step' = s1
  have hComm1 : stepCommitted s1.wal step'.stepId = true := hComm
  simp only [atomicCommit, hComm1, ↓reduceIte]

theorem idempotent_replay_after_crash_recover (s : DurableState)
    (step step' : WorkflowStep) (hId : step'.stepId = step.stepId) :
    let s1 := atomicCommit s step
    let s2 := atomicCommit (recover (crash s1)) step'
    s2.db = s1.db ∧ s2.outbox = s1.outbox := by
  intro s1 s2
  have hComm : stepCommitted (recover (crash s1)).wal step'.stepId = true := by
    change stepCommitted s1.wal step'.stepId = true
    rw [hId]
    exact stepCommitted_after_atomicCommit s step
  exact idempotent_replay (recover (crash s1)) step' hComm

/-! ## Section 3: Ideal vs. Faulty Semantics & Weak Bisimulation -/

structure ObservableDurable where
  wal    : List StepRecord
  db     : List DbEntry
  outbox : List OutboxEntry
  deriving DecidableEq, Repr

def observable (s : DurableState) : ObservableDurable :=
  { wal := s.wal, db := s.db, outbox := s.outbox }

theorem eq_of_observable_eq_of_ramSynced {s₁ s₂ : DurableState}
    (hObs : observable s₁ = observable s₂)
    (hSync₁ : RamSynced s₁) (hSync₂ : RamSynced s₂) : s₁ = s₂ := by
  cases s₁ with
  | mk pc₁ wal₁ ram₁ db₁ outbox₁ =>
    cases s₂ with
    | mk pc₂ wal₂ ram₂ db₂ outbox₂ =>
      simp only [observable, ObservableDurable.mk.injEq] at hObs
      rcases hObs with ⟨hWal, hDb, hOut⟩
      rcases hSync₁ with ⟨hRam₁, hPc₁⟩
      rcases hSync₂ with ⟨hRam₂, hPc₂⟩
      dsimp only at hRam₁ hPc₁ hRam₂ hPc₂
      subst hWal; subst hDb; subst hOut
      have hPcEq : pc₁ = pc₂ := hPc₁.trans hPc₂.symm
      have hRamEq : ram₁ = ram₂ := hRam₁.trans hRam₂.symm
      subst hPcEq; subst hRamEq; rfl

inductive IdealStep : DurableState → DurableState → Prop where
  | commit (s : DurableState) (step : WorkflowStep) (hSync : RamSynced s) :
      IdealStep s (atomicCommit s step)

inductive IdealTrace : DurableState → DurableState → Prop where
  | refl (s : DurableState) : IdealTrace s s
  | step {s₁ s₂ s₃ : DurableState} : IdealStep s₁ s₂ → IdealTrace s₂ s₃ → IdealTrace s₁ s₃

theorem IdealTrace.trans {s₁ s₂ s₃ : DurableState}
    (h₁ : IdealTrace s₁ s₂) (h₂ : IdealTrace s₂ s₃) : IdealTrace s₁ s₃ := by
  induction h₁ with
  | refl _ => exact h₂
  | step hStep _ ih => exact IdealTrace.step hStep (ih h₂)

inductive FaultyStep : DurableState → DurableState → Prop where
  | normal (s : DurableState) (step : WorkflowStep) (hSync : RamSynced s) :
      FaultyStep s (atomicCommit s step)
  | crash (s : DurableState) : FaultyStep s (crash s)
  | recover (s : DurableState) : FaultyStep s (recover s)

inductive FaultyTrace : DurableState → DurableState → Prop where
  | refl (s : DurableState) : FaultyTrace s s
  | step {s₁ s₂ s₃ : DurableState} : FaultyStep s₁ s₂ → FaultyTrace s₂ s₃ → FaultyTrace s₁ s₃

def CrashEquiv (sf si : DurableState) : Prop :=
  observable sf = observable si ∧ RamSynced si ∧ (sf.ram = none ∨ RamSynced sf)

theorem weak_bisim_forward {sf sf' si : DurableState}
    (hEquiv : CrashEquiv sf si) (hStep : FaultyStep sf sf') :
    ∃ si', IdealTrace si si' ∧ CrashEquiv sf' si' := by
  rcases hEquiv with ⟨hObs, hSyncI, _⟩
  cases hStep with
  | normal step hSyncF =>
    have hEq : sf = si := eq_of_observable_eq_of_ramSynced hObs hSyncF hSyncI
    subst hEq
    have hSync' := ramSynced_atomicCommit sf step hSyncI
    exact ⟨atomicCommit sf step,
      IdealTrace.step (IdealStep.commit sf step hSyncI) (IdealTrace.refl _),
      ⟨rfl, hSync', Or.inr hSync'⟩⟩
  | crash => exact ⟨si, IdealTrace.refl si, ⟨hObs, hSyncI, Or.inl rfl⟩⟩
  | recover => exact ⟨si, IdealTrace.refl si, ⟨hObs, hSyncI, Or.inr ⟨rfl, rfl⟩⟩⟩

theorem weak_bisim_backward {sf si si' : DurableState}
    (hEquiv : CrashEquiv sf si) (hStep : IdealStep si si') :
    ∃ sf', FaultyTrace sf sf' ∧ CrashEquiv sf' si' := by
  rcases hEquiv with ⟨hObs, hSyncI, hRamF⟩
  cases hStep with
  | commit step _ =>
    have hSync' := ramSynced_atomicCommit si step hSyncI
    cases hRamF with
    | inl _ =>
      have hRecEq : recover sf = si := eq_of_observable_eq_of_ramSynced hObs ⟨rfl, rfl⟩ hSyncI
      refine ⟨atomicCommit si step, ?_, ⟨rfl, hSync', Or.inr hSync'⟩⟩
      apply FaultyTrace.step (FaultyStep.recover sf)
      rw [hRecEq]
      exact FaultyTrace.step (FaultyStep.normal si step hSyncI) (FaultyTrace.refl _)
    | inr hSyncF =>
      have hEq : sf = si := eq_of_observable_eq_of_ramSynced hObs hSyncF hSyncI
      subst hEq
      exact ⟨atomicCommit sf step,
        FaultyTrace.step (FaultyStep.normal sf step hSyncI) (FaultyTrace.refl _),
        ⟨rfl, hSync', Or.inr hSync'⟩⟩

theorem weak_bisim_trace {sf sf' si : DurableState}
    (hEquiv : CrashEquiv sf si) (hTrace : FaultyTrace sf sf') :
    ∃ si', IdealTrace si si' ∧ CrashEquiv sf' si' := by
  induction hTrace generalizing si with
  | refl _ => exact ⟨si, IdealTrace.refl si, hEquiv⟩
  | step hStep _ ih =>
    obtain ⟨siMid, hIdeal₁, hEquivMid⟩ := weak_bisim_forward hEquiv hStep
    obtain ⟨si', hIdeal₂, hEquiv'⟩ := ih hEquivMid
    exact ⟨si', IdealTrace.trans hIdeal₁ hIdeal₂, hEquiv'⟩

/-- For any multi-step execution with arbitrary crashes/recoveries from `initState`,
    there exists a crash-free ideal execution matching observable durable state and `recover sf = si`. -/
theorem crash_recovery_bisimulation (sf : DurableState)
    (hTrace : FaultyTrace initState sf) :
    ∃ si, IdealTrace initState si ∧ CrashEquiv sf si ∧
          observable sf = observable si ∧ recover sf = si := by
  obtain ⟨si, hIdeal, hEquiv⟩ :=
    weak_bisim_trace ⟨rfl, ⟨rfl, rfl⟩, Or.inr ⟨rfl, rfl⟩⟩ hTrace
  exact ⟨si, hIdeal, hEquiv, hEquiv.1,
    eq_of_observable_eq_of_ramSynced hEquiv.1 ⟨rfl, rfl⟩ hEquiv.2.1⟩

/-! ## Section 4: E2 Transactional Outbox Atomic Invariant -/

def OutboxDbLockstep (s : DurableState) : Prop :=
  s.db.map (fun d => (d.stepId, d.event)) = s.outbox.map (fun o => (o.stepId, o.event))

def OutboxAtomicInvariant (s : DurableState) : Prop :=
  (∀ d ∈ s.db, ∃ o ∈ s.outbox, o.stepId = d.stepId ∧ o.event = d.event) ∧
  (∀ o ∈ s.outbox, ∃ d ∈ s.db, d.stepId = o.stepId ∧ d.event = o.event)

theorem outboxDbLockstep_atomicCommit (s : DurableState) (step : WorkflowStep)
    (hLock : OutboxDbLockstep s) : OutboxDbLockstep (atomicCommit s step) := by
  unfold atomicCommit
  split
  · exact hLock
  · simp only [OutboxDbLockstep, List.map_append, List.map_cons, List.map_nil]
    exact congrArg (· ++ [(step.stepId, step.event)]) hLock

theorem outboxDbLockstep_reachable {s : DurableState}
    (hReach : FaultyTrace initState s) : OutboxDbLockstep s := by
  suffices ∀ s₁ s₂, FaultyTrace s₁ s₂ → OutboxDbLockstep s₁ → OutboxDbLockstep s₂ from
    this initState s hReach rfl
  intro s₁ s₂ hTrace
  induction hTrace with
  | refl _ => exact id
  | step hStep _ ih =>
    intro hLock
    cases hStep with
    | normal step _ => exact ih (outboxDbLockstep_atomicCommit _ step hLock)
    | crash | recover => exact ih hLock

theorem outboxAtomicInvariant_of_lockstep {s : DurableState}
    (hLock : OutboxDbLockstep s) : OutboxAtomicInvariant s := by
  constructor
  · intro d hd
    have hMem : (d.stepId, d.event) ∈ s.db.map (fun x => (x.stepId, x.event)) :=
      List.mem_map_of_mem hd
    rw [hLock] at hMem
    rcases List.mem_map.mp hMem with ⟨o, ho, hEq⟩
    injection hEq with hId hEv
    exact ⟨o, ho, hId, hEv⟩
  · intro o ho
    have hMem : (o.stepId, o.event) ∈ s.outbox.map (fun x => (x.stepId, x.event)) :=
      List.mem_map_of_mem ho
    rw [← hLock] at hMem
    rcases List.mem_map.mp hMem with ⟨d, hd, hEq⟩
    injection hEq with hId hEv
    exact ⟨d, hd, hId, hEv⟩

/-- Across all reachable states, `db` and `outbox` maintain exact event correspondence. -/
theorem outbox_atomic_invariant (s : DurableState)
    (hReach : FaultyTrace initState s) : OutboxAtomicInvariant s :=
  outboxAtomicInvariant_of_lockstep (outboxDbLockstep_reachable hReach)

/-! ## Section 5: Saga Compensation Soundness -/

universe u

structure SagaStep (α : Type u) where
  doAction   : α → α
  undoAction : α → α
  undo_do    : ∀ s : α, undoAction (doAction s) = s

abbrev Saga (α : Type u) := List (SagaStep α)

def runForward {α : Type u} (steps : Saga α) (s₀ : α) : α :=
  steps.foldl (fun s step => step.doAction s) s₀

def runCompensations {α : Type u} (steps : Saga α) (s : α) : α :=
  steps.reverse.foldl (fun acc step => step.undoAction acc) s

theorem runCompensations_runForward {α : Type u} (steps : Saga α) (s₀ : α) :
    runCompensations steps (runForward steps s₀) = s₀ := by
  induction steps generalizing s₀ with
  | nil => rfl
  | cons step rest ih =>
    simp only [runForward, runCompensations, List.foldl_cons, List.reverse_cons,
      List.foldl_append, List.foldl_nil]
    have hRest :
        rest.reverse.foldl (fun acc st => st.undoAction acc)
          (rest.foldl (fun s st => st.doAction s) (step.doAction s₀)) = step.doAction s₀ :=
      ih (step.doAction s₀)
    rw [hRest]
    exact step.undo_do s₀

def sagaExecuteAndAbort {α : Type u} (saga : Saga α) (k : Nat) (s₀ : α) : α :=
  let executed := saga.take (k + 1)
  runCompensations executed (runForward executed s₀)

theorem saga_compensation_restores_state {α : Type u}
    (saga : Saga α) (k : Nat) (s₀ : α) : sagaExecuteAndAbort saga k s₀ = s₀ :=
  runCompensations_runForward (saga.take (k + 1)) s₀

def execIndexed {α : Type u} (doAct : Nat → α → α) : Nat → α → α
  | 0,     s => doAct 0 s
  | k + 1, s => doAct (k + 1) (execIndexed doAct k s)

def undoIndexed {α : Type u} (undoAct : Nat → α → α) : Nat → α → α
  | 0,     s => undoAct 0 s
  | k + 1, s => undoIndexed undoAct k (undoAct (k + 1) s)

theorem saga_indexed_compensation_restores_state {α : Type u}
    (doAct undoAct : Nat → α → α) (hInv : ∀ i s, undoAct i (doAct i s) = s)
    (k : Nat) (s₀ : α) : undoIndexed undoAct k (execIndexed doAct k s₀) = s₀ := by
  induction k with
  | zero => exact hInv 0 s₀
  | succ k ih => simp only [execIndexed, undoIndexed]; rw [hInv (k + 1)]; exact ih

end Gift05
