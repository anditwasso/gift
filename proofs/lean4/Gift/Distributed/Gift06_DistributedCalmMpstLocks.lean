-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift06: Canonical Lock Ordering, Epoch Fencing, CALM Convergence, and MPST Dual Sessions -/

namespace Gift06

/-! ## SECTION 1: Canonical Lock-Ordering Deadlock Freedom -/
section CanonicalLockOrdering

abbrev LockId := Nat
abbrev ThreadId := Nat

structure WaitGraph where
  edge : LockId → LockId → Prop

def CanonicalOrdered (G : WaitGraph) : Prop :=
  ∀ l₁ l₂ : LockId, G.edge l₁ l₂ → l₁ < l₂

inductive WaitPath (G : WaitGraph) : LockId → LockId → Prop where
  | single {l₁ l₂ : LockId} : G.edge l₁ l₂ → WaitPath G l₁ l₂
  | step {l₁ l₂ l₃ : LockId} : G.edge l₁ l₂ → WaitPath G l₂ l₃ → WaitPath G l₁ l₃

theorem waitPath_trans {G : WaitGraph} {l₁ l₂ l₃ : LockId}
    (h₁ : WaitPath G l₁ l₂) (h₂ : WaitPath G l₂ l₃) : WaitPath G l₁ l₃ := by
  induction h₁ with
  | single e => exact .step e h₂
  | step e _ ih => exact .step e (ih h₂)

theorem waitPath_strict_lt {G : WaitGraph} (hOrd : CanonicalOrdered G)
    {l₁ l₂ : LockId} (hPath : WaitPath G l₁ l₂) : l₁ < l₂ := by
  induction hPath with
  | single e => exact hOrd _ _ e
  | step e _ ih => exact Nat.lt_trans (hOrd _ _ e) ih

theorem canonical_lock_deadlock_freedom (G : WaitGraph) (hOrd : CanonicalOrdered G)
    (l : LockId) : ¬ WaitPath G l l :=
  fun hCycle => Nat.lt_irrefl l (waitPath_strict_lt hOrd hCycle)

structure ThreadLockSystem where
  holds : ThreadId → LockId → Prop
  waits : ThreadId → LockId → Prop

def ThreadLockSystem.waitGraph (sys : ThreadLockSystem) : WaitGraph where
  edge l₁ l₂ := ∃ t : ThreadId, sys.holds t l₁ ∧ sys.waits t l₂

def ThreadLockSystem.CanonicalDiscipline (sys : ThreadLockSystem) : Prop :=
  ∀ (t : ThreadId) (l₁ l₂ : LockId), sys.holds t l₁ → sys.waits t l₂ → l₁ < l₂

theorem thread_system_deadlock_freedom (sys : ThreadLockSystem)
    (hDisc : sys.CanonicalDiscipline) (l : LockId) :
    ¬ WaitPath sys.waitGraph l l :=
  canonical_lock_deadlock_freedom sys.waitGraph
    (fun l₁ l₂ ⟨t, hHolds, hWaits⟩ => hDisc t l₁ l₂ hHolds hWaits) l

end CanonicalLockOrdering

/-! ## SECTION 2: Epoch Fencing Token Safety -/
section EpochFencingTokenSafety

abbrev Epoch := Nat

structure WriteReq (Val : Type) where
  epoch : Epoch
  val : Val
  deriving Repr, DecidableEq

structure FencedStorage (Val : Type) where
  currentFence : Epoch
  data : Option Val
  deriving Repr, DecidableEq

def applyWrite {Val : Type} (s : FencedStorage Val) (w : WriteReq Val) :
    FencedStorage Val × Bool :=
  if w.epoch ≥ s.currentFence then ({ currentFence := w.epoch, data := some w.val }, true)
  else (s, false)

def applyWrites {Val : Type} (s : FencedStorage Val) (ws : List (WriteReq Val)) :
    FencedStorage Val :=
  ws.foldl (fun st w => (applyWrite st w).1) s

theorem applyWrite_accept {Val : Type} (s : FencedStorage Val) (w : WriteReq Val)
    (h : w.epoch ≥ s.currentFence) :
    applyWrite s w = ({ currentFence := w.epoch, data := some w.val }, true) := by
  simp [applyWrite, h]

theorem applyWrite_reject {Val : Type} (s : FencedStorage Val) (w : WriteReq Val)
    (h : w.epoch < s.currentFence) :
    applyWrite s w = (s, false) := by
  simp [applyWrite, Nat.not_le.mpr h]

theorem fence_monotonic_step {Val : Type} (s : FencedStorage Val) (w : WriteReq Val) :
    s.currentFence ≤ (applyWrite s w).1.currentFence := by
  unfold applyWrite
  split <;> first | assumption | exact Nat.le_refl _

theorem fence_monotonic_trace {Val : Type} (s : FencedStorage Val) (ws : List (WriteReq Val)) :
    s.currentFence ≤ (applyWrites s ws).currentFence := by
  induction ws generalizing s with
  | nil => exact Nat.le_refl _
  | cons w _ ih => exact Nat.le_trans (fence_monotonic_step s w) (ih (applyWrite s w).1)

theorem epoch_fencing_token_safety {Val : Type}
    (s₀ : FencedStorage Val)
    (e₁ e₂ : Epoch) (v₁ v₂ : Val)
    (hNewer : e₂ > e₁)
    (hFenced : e₂ ≥ s₀.currentFence)
    (ws : List (WriteReq Val)) :
    let s₁ := (applyWrite s₀ ⟨e₂, v₂⟩).1
    let sAfter := applyWrites s₁ ws
    applyWrite sAfter ⟨e₁, v₁⟩ = (sAfter, false) := by
  dsimp only
  have hS1 : (applyWrite s₀ ⟨e₂, v₂⟩).1.currentFence = e₂ := by
    rw [applyWrite_accept s₀ ⟨e₂, v₂⟩ hFenced]
  have hMono := fence_monotonic_trace (applyWrite s₀ ⟨e₂, v₂⟩).1 ws
  rw [hS1] at hMono
  exact applyWrite_reject _ ⟨e₁, v₁⟩ (Nat.lt_of_lt_of_le hNewer hMono)

end EpochFencingTokenSafety

/-! ## SECTION 3: CALM Monotone Convergence (Join-Semilattice) -/
section CalmConvergence

universe u

class JoinSemilattice (α : Type u) where
  join : α → α → α
  join_assoc : ∀ a b c : α, join (join a b) c = join a (join b c)
  join_comm : ∀ a b : α, join a b = join b a
  join_idem : ∀ a : α, join a a = a

infixl:65 " ⊔ " => JoinSemilattice.join

def JoinSemilattice.le {α : Type u} [JoinSemilattice α] (a b : α) : Prop :=
  a ⊔ b = b

theorem join_le_refl {α : Type u} [JoinSemilattice α] (a : α) :
    JoinSemilattice.le a a :=
  JoinSemilattice.join_idem a

theorem join_le_antisymm {α : Type u} [JoinSemilattice α] {a b : α}
    (hab : JoinSemilattice.le a b) (hba : JoinSemilattice.le b a) : a = b := by
  unfold JoinSemilattice.le at hab hba; rw [← hba, JoinSemilattice.join_comm, hab]

theorem join_le_trans {α : Type u} [JoinSemilattice α] {a b c : α}
    (hab : JoinSemilattice.le a b) (hbc : JoinSemilattice.le b c) :
    JoinSemilattice.le a c := by
  unfold JoinSemilattice.le at *; rw [← hbc, ← JoinSemilattice.join_assoc, hab]

theorem le_join_left {α : Type u} [JoinSemilattice α] (a b : α) :
    JoinSemilattice.le a (a ⊔ b) := by
  unfold JoinSemilattice.le; rw [← JoinSemilattice.join_assoc, JoinSemilattice.join_idem]

theorem le_join_right {α : Type u} [JoinSemilattice α] (a b : α) :
    JoinSemilattice.le b (a ⊔ b) := by
  rw [JoinSemilattice.join_comm]; exact le_join_left b a

theorem join_lub {α : Type u} [JoinSemilattice α] {a b c : α}
    (hac : JoinSemilattice.le a c) (hbc : JoinSemilattice.le b c) :
    JoinSemilattice.le (a ⊔ b) c := by
  unfold JoinSemilattice.le at *; rw [JoinSemilattice.join_assoc, hbc, hac]

def mergeAll {α : Type u} [JoinSemilattice α] (init : α) (msgs : List α) : α :=
  msgs.foldl JoinSemilattice.join init

theorem mergeAll_init_join {α : Type u} [JoinSemilattice α]
    (a b : α) (msgs : List α) :
    mergeAll (a ⊔ b) msgs = a ⊔ mergeAll b msgs := by
  induction msgs generalizing b with
  | nil => rfl
  | cons m _ ih =>
      simp only [mergeAll, List.foldl]
      rw [JoinSemilattice.join_assoc]
      exact ih (b ⊔ m)

theorem mergeAll_cons_eq {α : Type u} [JoinSemilattice α]
    (init m : α) (ms : List α) :
    mergeAll init (m :: ms) = m ⊔ mergeAll init ms := by
  simp only [mergeAll, List.foldl]
  rw [JoinSemilattice.join_comm init m]
  exact mergeAll_init_join m init ms

theorem mergeAll_monotone_init {α : Type u} [JoinSemilattice α]
    (init : α) (msgs : List α) :
    JoinSemilattice.le init (mergeAll init msgs) := by
  induction msgs with
  | nil => exact join_le_refl init
  | cons m ms ih =>
      rw [mergeAll_cons_eq]
      exact join_le_trans ih (le_join_right m (mergeAll init ms))

theorem mergeAll_mem_le {α : Type u} [JoinSemilattice α]
    (init m : α) (msgs : List α) (hMem : m ∈ msgs) :
    JoinSemilattice.le m (mergeAll init msgs) := by
  induction msgs with
  | nil => cases hMem
  | cons x xs ih =>
    rw [mergeAll_cons_eq]
    cases hMem with
    | head => exact le_join_left m (mergeAll init xs)
    | tail _ hTail => exact join_le_trans (ih hTail) (le_join_right x (mergeAll init xs))

theorem mergeAll_subset_le {α : Type u} [JoinSemilattice α]
    (init : α) (xs ys : List α) (hSub : ∀ m, m ∈ xs → m ∈ ys) :
    JoinSemilattice.le (mergeAll init xs) (mergeAll init ys) := by
  induction xs with
  | nil => exact mergeAll_monotone_init init ys
  | cons x xs' ih =>
    rw [mergeAll_cons_eq]
    exact join_lub (mergeAll_mem_le init x ys (hSub x (.head xs')))
      (ih fun m hm => hSub m (.tail x hm))

theorem calm_convergence_same_set {α : Type u} [JoinSemilattice α]
    (init : α) (xs ys : List α) (hSame : ∀ m, m ∈ xs ↔ m ∈ ys) :
    mergeAll init xs = mergeAll init ys :=
  join_le_antisymm
    (mergeAll_subset_le init xs ys fun m h => (hSame m).mp h)
    (mergeAll_subset_le init ys xs fun m h => (hSame m).mpr h)

inductive ListPerm {α : Type u} : List α → List α → Prop where
  | nil : ListPerm [] []
  | skip (x : α) {l₁ l₂ : List α} : ListPerm l₁ l₂ → ListPerm (x :: l₁) (x :: l₂)
  | swap (x y : α) (l : List α) : ListPerm (y :: x :: l) (x :: y :: l)
  | trans {l₁ l₂ l₃ : List α} : ListPerm l₁ l₂ → ListPerm l₂ l₃ → ListPerm l₁ l₃

theorem listPerm_mem_iff {α : Type u} {xs ys : List α} (hP : ListPerm xs ys) (m : α) :
    m ∈ xs ↔ m ∈ ys := by
  induction hP with
  | nil => exact Iff.rfl
  | skip _ _ ih => simp only [List.mem_cons, ih]
  | swap _ _ _ =>
    simp only [List.mem_cons]
    exact ⟨fun
        | .inl h => .inr (.inl h)
        | .inr (.inl h) => .inl h
        | .inr (.inr h) => .inr (.inr h),
      fun
        | .inl h => .inr (.inl h)
        | .inr (.inl h) => .inl h
        | .inr (.inr h) => .inr (.inr h)⟩
  | trans _ _ ih₁ ih₂ => exact Iff.trans ih₁ ih₂

theorem calm_perm_convergence {α : Type u} [JoinSemilattice α]
    (init : α) {xs ys : List α} (hP : ListPerm xs ys) :
    mergeAll init xs = mergeAll init ys :=
  calm_convergence_same_set init xs ys (listPerm_mem_iff hP)

theorem calm_duplicate_convergence {α : Type u} [JoinSemilattice α]
    (init x : α) (xs : List α) :
    mergeAll init (x :: x :: xs) = mergeAll init (x :: xs) :=
  calm_convergence_same_set init (x :: x :: xs) (x :: xs) fun _ => by
    simp only [List.mem_cons]
    exact ⟨fun
        | .inl h => .inl h
        | .inr h => h,
      .inr⟩

theorem calm_replay_convergence {α : Type u} [JoinSemilattice α]
    (init : α) (xs : List α) :
    mergeAll init (xs ++ xs) = mergeAll init xs :=
  calm_convergence_same_set init (xs ++ xs) xs fun _ => by
    rw [List.mem_append]; exact ⟨fun h => h.elim id id, .inl⟩

instance : JoinSemilattice Nat where
  join := Nat.max
  join_assoc := Nat.max_assoc
  join_comm := Nat.max_comm
  join_idem := Nat.max_self

end CalmConvergence

/-! ## SECTION 4: MPST Binary/Dual Session Types & Dual Session Progress -/
section MpstDualSession

inductive SessionTy (T : Type) where
  | endS : SessionTy T
  | send : T → SessionTy T → SessionTy T
  | recv : T → SessionTy T → SessionTy T
  deriving Repr, DecidableEq

def dual {T : Type} : SessionTy T → SessionTy T
  | .endS => .endS
  | .send t s => .recv t (dual s)
  | .recv t s => .send t (dual s)

theorem dual_involutive {T : Type} (s : SessionTy T) : dual (dual s) = s := by
  induction s with
  | endS => rfl
  | send _ _ ih | recv _ _ ih => simp only [dual, ih]

def IsDual {T : Type} (s₁ s₂ : SessionTy T) : Prop :=
  s₂ = dual s₁

inductive SessionStep {T : Type} :
    SessionTy T × SessionTy T → T → SessionTy T × SessionTy T → Prop where
  | sendRecv (t : T) (s₁ s₂ : SessionTy T) : SessionStep (.send t s₁, .recv t s₂) t (s₁, s₂)
  | recvSend (t : T) (s₁ s₂ : SessionTy T) : SessionStep (.recv t s₁, .send t s₂) t (s₁, s₂)

def BothTerminated {T : Type} (cfg : SessionTy T × SessionTy T) : Prop :=
  cfg.1 = .endS ∧ cfg.2 = .endS

theorem dual_session_preservation {T : Type}
    {s₁ s₂ s₁' s₂' : SessionTy T} {t : T}
    (hDual : IsDual s₁ s₂)
    (hStep : SessionStep (s₁, s₂) t (s₁', s₂')) :
    IsDual s₁' s₂' := by
  cases hStep <;> (unfold IsDual at hDual ⊢; simp only [dual] at hDual; cases hDual; rfl)

theorem dual_session_progress {T : Type} (s₁ s₂ : SessionTy T) (hDual : IsDual s₁ s₂) :
    BothTerminated (s₁, s₂) ∨
    ∃ (t : T) (s₁' s₂' : SessionTy T),
      SessionStep (s₁, s₂) t (s₁', s₂') ∧ IsDual s₁' s₂' := by
  unfold IsDual at hDual; subst hDual
  cases s₁ with
  | endS => exact .inl ⟨rfl, rfl⟩
  | send t s' => exact .inr ⟨t, s', dual s', .sendRecv t s' (dual s'), rfl⟩
  | recv t s' => exact .inr ⟨t, s', dual s', .recvSend t s' (dual s'), rfl⟩

inductive SessionSteps {T : Type} :
    SessionTy T × SessionTy T → List T → SessionTy T × SessionTy T → Prop where
  | refl (cfg : SessionTy T × SessionTy T) : SessionSteps cfg [] cfg
  | step {cfg₁ cfg₂ cfg₃ : SessionTy T × SessionTy T} {t : T} {ts : List T} :
      SessionStep cfg₁ t cfg₂ → SessionSteps cfg₂ ts cfg₃ → SessionSteps cfg₁ (t :: ts) cfg₃

theorem dual_session_termination {T : Type} (s : SessionTy T) :
    ∃ ts : List T, SessionSteps (s, dual s) ts (.endS, .endS) := by
  induction s with
  | endS => exact ⟨[], .refl (.endS, .endS)⟩
  | send t s' ih =>
      rcases ih with ⟨ts, h⟩
      exact ⟨t :: ts, .step (.sendRecv t s' (dual s')) h⟩
  | recv t s' ih =>
      rcases ih with ⟨ts, h⟩
      exact ⟨t :: ts, .step (.recvSend t s' (dual s')) h⟩

end MpstDualSession

end Gift06
