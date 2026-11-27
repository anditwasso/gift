-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift 05: PersistedCps Crash-Recovery Weak Bisimulation, Idempotent Replay,
# E2 Transactional Outbox Invariant, and Saga Compensation Soundness

Pure Lean 4.36.0 core formalization (no Mathlib, zero `sorry`, zero custom axioms)
corresponding to Gift Doc 96.

## Contents
1. Durable workflow state (`DurableState`), deterministic WAL replay (`replayWal`),
   crash (`crash`), and recovery (`recover`).
2. E2 Transactional Outbox atomic commit (`atomicCommit`) and idempotent replay
   (`idempotent_replay`, `idempotent_replay_after_commit`,
   `idempotent_replay_after_crash_recover`).
3. Ideal crash-free transitions (`IdealStep`, `IdealTrace`) vs. crash-faulty
   transitions (`FaultyStep`, `FaultyTrace`).
4. Weak bisimulation / crash-equivalence (`CrashEquiv`), forward & backward
   weak bisimulation (`weak_bisim_forward`, `weak_bisim_backward`), and
   `crash_recovery_bisimulation`.
5. E2 Transactional Outbox atomic invariant (`OutboxAtomicInvariant`,
   `outbox_atomic_invariant`).
6. Saga workflow forward/compensation semantics and soundness
   (`saga_compensation_restores_state`, `saga_indexed_compensation_restores_state`).
-/

/-! ## Section 1: Durable Workflow State & WAL Recovery -/

abbrev StepId  := Nat
abbrev Pc      := Nat
abbrev Payload := Nat
abbrev EventId := Nat

/-- A domain event emitted by a workflow step. -/
structure DomainEvent where
  stepId  : StepId
  eventId : EventId
  payload : Payload
  deriving DecidableEq, Repr

/-- A committed database record pairing the step id and domain event. -/
structure DbEntry where
  stepId : StepId
  event  : DomainEvent
  deriving DecidableEq, Repr

/-- An outbox entry in the E2 Transactional Outbox log. -/
structure OutboxEntry where
  stepId     : StepId
  event      : DomainEvent
  dispatched : Bool := false
  deriving DecidableEq, Repr

/-- Volatile continuation / RAM frame reconstructed deterministically from the WAL. -/
structure RamFrame where
  pc  : Pc
  acc : Payload
  deriving DecidableEq, Repr

/-- A durable Write-Ahead Log (WAL) checkpoint record for a committed CPS step. -/
structure StepRecord where
  stepId : StepId
  nextPc : Pc
  newAcc : Payload
  event  : DomainEvent
  deriving DecidableEq, Repr

/-- Complete durable + volatile state of a `PersistedCps` workflow instance. -/
structure DurableState where
  pc     : Pc
  wal    : List StepRecord
  ram    : Option RamFrame
  db     : List DbEntry
  outbox : List OutboxEntry
  deriving DecidableEq, Repr

/-- Initial volatile RAM frame before any step has committed. -/
def initRam : RamFrame :=
  { pc := 0, acc := 0 }

/-- Initial durable workflow state. -/
def initState : DurableState :=
  { pc     := 0
    wal    := []
    ram    := some initRam
    db     := []
    outbox := [] }

/-- Deterministic WAL fold step reconstructing the volatile continuation frame. -/
def applyWalRecord (_ : RamFrame) (r : StepRecord) : RamFrame :=
  { pc := r.nextPc, acc := r.newAcc }

/-- Deterministic WAL replay reconstructing the volatile `RamFrame` from `wal`. -/
def replayWal (wal : List StepRecord) : RamFrame :=
  wal.foldl applyWalRecord initRam

theorem replayWal_nil : replayWal [] = initRam := rfl

theorem replayWal_append_singleton (wal : List StepRecord) (r : StepRecord) :
    replayWal (wal ++ [r]) = { pc := r.nextPc, acc := r.newAcc } := by
  simp [replayWal, applyWalRecord]

/-- Predicate asserting that volatile RAM and `pc` are live and synchronized
    with the durable WAL checkpoint. -/
def RamSynced (s : DurableState) : Prop :=
  s.ram = some (replayWal s.wal) ∧ s.pc = (replayWal s.wal).pc

theorem ramSynced_initState : RamSynced initState := by
  exact ⟨rfl, rfl⟩

/-- Crash transition: wipes volatile `ram` while preserving `wal`, `db`, and `outbox`. -/
def crash (s : DurableState) : DurableState :=
  { s with ram := none }

/-- Deterministic WAL recovery: reconstructs `ram` and `pc` from `wal`,
    preserving `wal`, `db`, and `outbox`. -/
def recover (s : DurableState) : DurableState :=
  let frame := replayWal s.wal
  { s with pc := frame.pc, ram := some frame }

theorem ramSynced_recover (s : DurableState) : RamSynced (recover s) := by
  exact ⟨rfl, rfl⟩

/-- **Theorem 1 (`recover_after_crash_exact`)**:
    Crashing and recovering restores the exact pre-crash durable checkpoint state. -/
theorem recover_after_crash_exact (s : DurableState) (hSync : RamSynced s) :
    recover (crash s) = s := by
  rcases hSync with ⟨hRam, hPc⟩
  cases s with
  | mk pc wal ram db outbox =>
    simp only [crash, recover] at *
    simp [hRam, hPc]

/-! ## Section 2: E2 Transactional Outbox Atomic Commit & Idempotent Replay -/

/-- A single workflow step to be executed by `PersistedCps`. -/
structure WorkflowStep where
  stepId   : StepId
  nextPc   : Pc
  newAcc   : Payload
  event    : DomainEvent
  hEventId : event.stepId = stepId
  deriving Repr

/-- Decidable check for whether `stepId` is already durably committed in `wal`. -/
def stepCommitted (wal : List StepRecord) (sid : StepId) : Bool :=
  wal.any (fun r => r.stepId == sid)

/-- E2 Transactional Outbox atomic commit transition:
    - If `step.stepId` is already committed in `wal`, replay is a strict no-op.
    - Otherwise, atomically appends the WAL checkpoint record, DB mutation, and
      outbox entry in one indivisible transaction and advances `pc` and `ram`. -/
def atomicCommit (s : DurableState) (step : WorkflowStep) : DurableState :=
  if stepCommitted s.wal step.stepId then
    s
  else
    let walRec : StepRecord :=
      { stepId := step.stepId
        nextPc := step.nextPc
        newAcc := step.newAcc
        event  := step.event }
    let dbEntry : DbEntry :=
      { stepId := step.stepId
        event  := step.event }
    let outboxEntry : OutboxEntry :=
      { stepId     := step.stepId
        event      := step.event
        dispatched := false }
    let nextFrame : RamFrame :=
      { pc := step.nextPc, acc := step.newAcc }
    { pc     := step.nextPc
      wal    := s.wal ++ [walRec]
      ram    := some nextFrame
      db     := s.db ++ [dbEntry]
      outbox := s.outbox ++ [outboxEntry] }

theorem ramSynced_atomicCommit (s : DurableState) (step : WorkflowStep)
    (hSync : RamSynced s) : RamSynced (atomicCommit s step) := by
  unfold atomicCommit
  split
  · exact hSync
  · constructor
    · simp [replayWal_append_singleton]
    · simp [replayWal_append_singleton]

theorem atomicCommit_noop_of_committed (s : DurableState) (step : WorkflowStep)
    (hComm : stepCommitted s.wal step.stepId = true) :
    atomicCommit s step = s := by
  simp [atomicCommit, hComm]

/-- **Theorem 2 (`idempotent_replay`)**:
    Replaying an already-committed step `stepId` is a strict no-op on `db` and `outbox`. -/
theorem idempotent_replay (s : DurableState) (step : WorkflowStep)
    (hComm : stepCommitted s.wal step.stepId = true) :
    (atomicCommit s step).db = s.db ∧ (atomicCommit s step).outbox = s.outbox := by
  have hEq := atomicCommit_noop_of_committed s step hComm
  exact ⟨congrArg DurableState.db hEq, congrArg DurableState.outbox hEq⟩

theorem stepCommitted_after_atomicCommit (s : DurableState) (step : WorkflowStep) :
    stepCommitted (atomicCommit s step).wal step.stepId = true := by
  unfold atomicCommit
  split
  · next h => exact h
  · simp [stepCommitted]

/-- Replaying a step immediately after committing it (even with a duplicate
    `WorkflowStep` carrying the same `stepId`) is a strict no-op on the entire state. -/
theorem idempotent_replay_after_commit (s : DurableState) (step step' : WorkflowStep)
    (hId : step'.stepId = step.stepId) :
    atomicCommit (atomicCommit s step) step' = atomicCommit s step := by
  apply atomicCommit_noop_of_committed
  rw [hId]
  exact stepCommitted_after_atomicCommit s step

/-- Replaying a committed step even after an intervening crash and recovery
    is a strict no-op on `db` and `outbox`. -/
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

/-- Observable durable projection (the crash-invariant persistent state). -/
structure ObservableDurable where
  wal    : List StepRecord
  db     : List DbEntry
  outbox : List OutboxEntry
  deriving DecidableEq, Repr

def observable (s : DurableState) : ObservableDurable :=
  { wal := s.wal, db := s.db, outbox := s.outbox }

theorem observable_crash (s : DurableState) : observable (crash s) = observable s := rfl

theorem observable_recover (s : DurableState) : observable (recover s) = observable s := rfl

/-- Two live, WAL-synced states with identical observable durable state are identical. -/
theorem eq_of_observable_eq_of_ramSynced {s₁ s₂ : DurableState}
    (hObs : observable s₁ = observable s₂)
    (hSync₁ : RamSynced s₁) (hSync₂ : RamSynced s₂) :
    s₁ = s₂ := by
  cases s₁ with
  | mk pc₁ wal₁ ram₁ db₁ outbox₁ =>
    cases s₂ with
    | mk pc₂ wal₂ ram₂ db₂ outbox₂ =>
      simp only [observable, ObservableDurable.mk.injEq] at hObs
      rcases hObs with ⟨hWal, hDb, hOut⟩
      rcases hSync₁ with ⟨hRam₁, hPc₁⟩
      rcases hSync₂ with ⟨hRam₂, hPc₂⟩
      dsimp only at hRam₁ hPc₁ hRam₂ hPc₂
      subst hWal
      subst hDb
      subst hOut
      have hPcEq : pc₁ = pc₂ := hPc₁.trans hPc₂.symm
      have hRamEq : ram₁ = ram₂ := hRam₁.trans hRam₂.symm
      subst hPcEq
      subst hRamEq
      rfl

/-- Ideal crash-free single-step transition. -/
inductive IdealStep : DurableState → DurableState → Prop where
  | commit (s : DurableState) (step : WorkflowStep) (hSync : RamSynced s) :
      IdealStep s (atomicCommit s step)

/-- Multi-step reflexive-transitive closure of `IdealStep`. -/
inductive IdealTrace : DurableState → DurableState → Prop where
  | refl (s : DurableState) : IdealTrace s s
  | step {s₁ s₂ s₃ : DurableState} :
      IdealStep s₁ s₂ → IdealTrace s₂ s₃ → IdealTrace s₁ s₃

theorem IdealTrace.trans {s₁ s₂ s₃ : DurableState}
    (h₁ : IdealTrace s₁ s₂) (h₂ : IdealTrace s₂ s₃) : IdealTrace s₁ s₃ := by
  induction h₁ with
  | refl _ => exact h₂
  | step hStep _ ih => exact IdealTrace.step hStep (ih h₂)

/-- Crash-faulty single-step transition:
    - `normal`: execute an atomic commit while live and WAL-synced
    - `crash`: wipe volatile RAM while preserving `wal`, `db`, `outbox`
    - `recover`: deterministically reconstruct `ram` and `pc` from `wal` -/
inductive FaultyStep : DurableState → DurableState → Prop where
  | normal (s : DurableState) (step : WorkflowStep) (hSync : RamSynced s) :
      FaultyStep s (atomicCommit s step)
  | crash (s : DurableState) :
      FaultyStep s (crash s)
  | recover (s : DurableState) :
      FaultyStep s (recover s)

/-- Multi-step reflexive-transitive closure of `FaultyStep`. -/
inductive FaultyTrace : DurableState → DurableState → Prop where
  | refl (s : DurableState) : FaultyTrace s s
  | step {s₁ s₂ s₃ : DurableState} :
      FaultyStep s₁ s₂ → FaultyTrace s₂ s₃ → FaultyTrace s₁ s₃

theorem FaultyTrace.trans {s₁ s₂ s₃ : DurableState}
    (h₁ : FaultyTrace s₁ s₂) (h₂ : FaultyTrace s₂ s₃) : FaultyTrace s₁ s₃ := by
  induction h₁ with
  | refl _ => exact h₂
  | step hStep _ ih => exact FaultyTrace.step hStep (ih h₂)

/-- Weak bisimulation / crash-equivalence relation `CrashEquiv` between
    a crash-faulty state `sf` and an ideal crash-free state `si`. -/
def CrashEquiv (sf si : DurableState) : Prop :=
  observable sf = observable si ∧
  RamSynced si ∧
  (sf.ram = none ∨ RamSynced sf)

theorem crashEquiv_refl (s : DurableState) (hSync : RamSynced s) :
    CrashEquiv s s :=
  ⟨rfl, hSync, Or.inr hSync⟩

/-- Forward weak simulation: every faulty step is matched by 0 or 1 ideal steps. -/
theorem weak_bisim_forward {sf sf' si : DurableState}
    (hEquiv : CrashEquiv sf si) (hStep : FaultyStep sf sf') :
    ∃ si', IdealTrace si si' ∧ CrashEquiv sf' si' := by
  rcases hEquiv with ⟨hObs, hSyncI, _⟩
  cases hStep with
  | normal step hSyncF =>
    have hEq : sf = si := eq_of_observable_eq_of_ramSynced hObs hSyncF hSyncI
    subst hEq
    refine ⟨atomicCommit sf step,
      IdealTrace.step (IdealStep.commit sf step hSyncI) (IdealTrace.refl _), ?_⟩
    exact crashEquiv_refl _ (ramSynced_atomicCommit sf step hSyncI)
  | crash =>
    refine ⟨si, IdealTrace.refl si, ?_⟩
    exact ⟨hObs, hSyncI, Or.inl rfl⟩
  | recover =>
    refine ⟨si, IdealTrace.refl si, ?_⟩
    exact ⟨hObs, hSyncI, Or.inr (ramSynced_recover sf)⟩

/-- Backward weak simulation: every ideal step is matched by 1 or 2 faulty steps
    (a recovery step if currently crashed, followed by the normal commit step). -/
theorem weak_bisim_backward {sf si si' : DurableState}
    (hEquiv : CrashEquiv sf si) (hStep : IdealStep si si') :
    ∃ sf', FaultyTrace sf sf' ∧ CrashEquiv sf' si' := by
  rcases hEquiv with ⟨hObs, hSyncI, hRamF⟩
  cases hStep with
  | commit step _ =>
    cases hRamF with
    | inl _ =>
      have hRecSync : RamSynced (recover sf) := ramSynced_recover sf
      have hRecEq : recover sf = si :=
        eq_of_observable_eq_of_ramSynced hObs hRecSync hSyncI
      refine ⟨atomicCommit si step, ?_, crashEquiv_refl _ (ramSynced_atomicCommit si step hSyncI)⟩
      apply FaultyTrace.step (FaultyStep.recover sf)
      rw [hRecEq]
      exact FaultyTrace.step (FaultyStep.normal si step hSyncI) (FaultyTrace.refl _)
    | inr hSyncF =>
      have hEq : sf = si := eq_of_observable_eq_of_ramSynced hObs hSyncF hSyncI
      subst hEq
      refine ⟨atomicCommit sf step,
        FaultyTrace.step (FaultyStep.normal sf step hSyncI) (FaultyTrace.refl _),
        crashEquiv_refl _ (ramSynced_atomicCommit sf step hSyncI)⟩

/-- Multi-step forward weak simulation lifting `weak_bisim_forward` to arbitrary traces. -/
theorem weak_bisim_trace {sf sf' si : DurableState}
    (hEquiv : CrashEquiv sf si) (hTrace : FaultyTrace sf sf') :
    ∃ si', IdealTrace si si' ∧ CrashEquiv sf' si' := by
  induction hTrace generalizing si with
  | refl _ =>
    exact ⟨si, IdealTrace.refl si, hEquiv⟩
  | step hStep _ ih =>
    obtain ⟨siMid, hIdeal₁, hEquivMid⟩ := weak_bisim_forward hEquiv hStep
    obtain ⟨si', hIdeal₂, hEquiv'⟩ := ih hEquivMid
    exact ⟨si', IdealTrace.trans hIdeal₁ hIdeal₂, hEquiv'⟩

/-- **Theorem 3 (`crash_recovery_bisimulation`)**:
    For ANY multi-step execution with arbitrary crashes and recoveries starting
    from `initState`, there exists a crash-free ideal execution whose observable
    durable state (`wal`, `db`, `outbox`) matches exactly (and recovering the
    faulty state yields the exact ideal state). -/
theorem crash_recovery_bisimulation (sf : DurableState)
    (hTrace : FaultyTrace initState sf) :
    ∃ si, IdealTrace initState si ∧
          CrashEquiv sf si ∧
          observable sf = observable si ∧
          recover sf = si := by
  obtain ⟨si, hIdeal, hEquiv⟩ :=
    weak_bisim_trace (crashEquiv_refl initState ramSynced_initState) hTrace
  have hObs : observable sf = observable si := hEquiv.1
  have hRec : recover sf = si :=
    eq_of_observable_eq_of_ramSynced hObs (ramSynced_recover sf) hEquiv.2.1
  exact ⟨si, hIdeal, hEquiv, hObs, hRec⟩

/-! ## Section 4: E2 Transactional Outbox Atomic Invariant -/

/-- Structural lockstep invariant: the sequence of `(stepId, event)` pairs in `db`
    is identical to the sequence of `(stepId, event)` pairs in `outbox`. -/
def OutboxDbLockstep (s : DurableState) : Prop :=
  s.db.map (fun d => (d.stepId, d.event)) =
  s.outbox.map (fun o => (o.stepId, o.event))

/-- E2 Transactional Outbox Invariant:
    1. Every committed domain event in `db` has a matching entry in `outbox`.
    2. No phantom outbox entry exists without a matching committed entry in `db`. -/
def OutboxAtomicInvariant (s : DurableState) : Prop :=
  (∀ d ∈ s.db, ∃ o ∈ s.outbox, o.stepId = d.stepId ∧ o.event = d.event) ∧
  (∀ o ∈ s.outbox, ∃ d ∈ s.db, d.stepId = o.stepId ∧ d.event = o.event)

theorem outboxDbLockstep_initState : OutboxDbLockstep initState := rfl

theorem outboxDbLockstep_atomicCommit (s : DurableState) (step : WorkflowStep)
    (hLock : OutboxDbLockstep s) :
    OutboxDbLockstep (atomicCommit s step) := by
  unfold atomicCommit
  split
  · exact hLock
  · simp only [OutboxDbLockstep, List.map_append, List.map_cons, List.map_nil]
    exact congrArg (· ++ [(step.stepId, step.event)]) hLock

theorem outboxDbLockstep_faultyStep {s s' : DurableState}
    (hLock : OutboxDbLockstep s) (hStep : FaultyStep s s') :
    OutboxDbLockstep s' := by
  cases hStep with
  | normal step _ => exact outboxDbLockstep_atomicCommit s step hLock
  | crash         => exact hLock
  | recover       => exact hLock

theorem outboxDbLockstep_reachable {s : DurableState}
    (hReach : FaultyTrace initState s) :
    OutboxDbLockstep s := by
  suffices ∀ s₁ s₂, FaultyTrace s₁ s₂ → OutboxDbLockstep s₁ → OutboxDbLockstep s₂ from
    this initState s hReach outboxDbLockstep_initState
  intro s₁ s₂ hTrace
  induction hTrace with
  | refl _ => intro h; exact h
  | step hStep _ ih =>
    intro hLock
    exact ih (outboxDbLockstep_faultyStep hLock hStep)

theorem outboxAtomicInvariant_of_lockstep {s : DurableState}
    (hLock : OutboxDbLockstep s) :
    OutboxAtomicInvariant s := by
  constructor
  · intro d hd
    have hMemDb : (d.stepId, d.event) ∈ s.db.map (fun x => (x.stepId, x.event)) :=
      List.mem_map_of_mem hd
    rw [hLock] at hMemDb
    rcases List.mem_map.mp hMemDb with ⟨o, ho, hEq⟩
    injection hEq with hId hEv
    exact ⟨o, ho, hId, hEv⟩
  · intro o ho
    have hMemOut : (o.stepId, o.event) ∈ s.outbox.map (fun x => (x.stepId, x.event)) :=
      List.mem_map_of_mem ho
    rw [← hLock] at hMemOut
    rcases List.mem_map.mp hMemOut with ⟨d, hd, hEq⟩
    injection hEq with hId hEv
    exact ⟨d, hd, hId, hEv⟩

/-- **Theorem 4 (`outbox_atomic_invariant`)**:
    Across all reachable states (including arbitrary crashes and recoveries),
    every committed domain event in `db` has a matching outbox entry, and no
    phantom outbox entry exists without a matching DB commit. -/
theorem outbox_atomic_invariant (s : DurableState)
    (hReach : FaultyTrace initState s) :
    OutboxAtomicInvariant s :=
  outboxAtomicInvariant_of_lockstep (outboxDbLockstep_reachable hReach)

/-! ## Section 5: Saga Compensation Soundness -/

/-- A compensable Saga step on state space `α` with forward action `doAction`
    and compensating action `undoAction` satisfying `undoAction (doAction s) = s`. -/
structure SagaStep (α : Type u) where
  doAction   : α → α
  undoAction : α → α
  undo_do    : ∀ s : α, undoAction (doAction s) = s

/-- A Saga workflow is a finite sequence of compensable steps `0, 1, ..., n-1`. -/
abbrev Saga (α : Type u) := List (SagaStep α)

/-- Execute a list of Saga steps forward in order (`0..k`). -/
def runForward {α : Type u} (steps : Saga α) (s₀ : α) : α :=
  steps.foldl (fun s step => step.doAction s) s₀

/-- Execute compensations of a list of Saga steps in reverse order (`k..0`). -/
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
          (rest.foldl (fun s st => st.doAction s) (step.doAction s₀)) =
        step.doAction s₀ :=
      ih (step.doAction s₀)
    rw [hRest]
    exact step.undo_do s₀

/-- Execute steps `0..k` (the prefix `saga.take (k + 1)`) forward, then abort
    and execute their compensations `k..0` in reverse order. -/
def sagaExecuteAndAbort {α : Type u} (saga : Saga α) (k : Nat) (s₀ : α) : α :=
  let executed := saga.take (k + 1)
  runCompensations executed (runForward executed s₀)

/-- **Theorem 5 (`saga_compensation_restores_state`)**:
    If a Saga executes steps `0..k` and then aborts and runs compensations
    `k..0` in reverse order, the final state equals the initial state `s₀`. -/
theorem saga_compensation_restores_state {α : Type u}
    (saga : Saga α) (k : Nat) (s₀ : α) :
    sagaExecuteAndAbort saga k s₀ = s₀ :=
  runCompensations_runForward (saga.take (k + 1)) s₀

/-- Indexed formulation: forward execution of `do_0, do_1, ..., do_k`. -/
def execIndexed {α : Type u} (doAct : Nat → α → α) : Nat → α → α
  | 0,     s => doAct 0 s
  | k + 1, s => doAct (k + 1) (execIndexed doAct k s)

/-- Indexed formulation: reverse compensation `undo_k, ..., undo_1, undo_0`. -/
def undoIndexed {α : Type u} (undoAct : Nat → α → α) : Nat → α → α
  | 0,     s => undoAct 0 s
  | k + 1, s => undoIndexed undoAct k (undoAct (k + 1) s)

/-- Companion indexed Saga compensation soundness theorem for `0..k` and `k..0`. -/
theorem saga_indexed_compensation_restores_state {α : Type u}
    (doAct undoAct : Nat → α → α)
    (hInv : ∀ i s, undoAct i (doAct i s) = s)
    (k : Nat) (s₀ : α) :
    undoIndexed undoAct k (execIndexed doAct k s₀) = s₀ := by
  induction k with
  | zero =>
    exact hInv 0 s₀
  | succ k ih =>
    simp only [execIndexed, undoIndexed]
    rw [hInv (k + 1)]
    exact ih

/-! ## Section 6: Axiom Verification (`#print axioms`) -/

#print axioms recover_after_crash_exact
#print axioms idempotent_replay
#print axioms idempotent_replay_after_commit
#print axioms idempotent_replay_after_crash_recover
#print axioms weak_bisim_forward
#print axioms weak_bisim_backward
#print axioms crash_recovery_bisimulation
#print axioms outbox_atomic_invariant
#print axioms saga_compensation_restores_state
#print axioms saga_indexed_compensation_restores_state
