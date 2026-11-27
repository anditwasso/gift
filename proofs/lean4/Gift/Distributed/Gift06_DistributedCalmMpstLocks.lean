-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift 06: Distributed Systems, CALM Convergence, MPST Duality, and Canonical Lock Ordering

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom axioms) covering Gift Docs 96 & 80:

1. **Canonical Lock-Ordering Deadlock Freedom**:
   Locks indexed by `Nat` with strict total order `<`. Any wait-for graph respecting
   canonical lock ordering (`l₁ < l₂`) admits no non-empty wait-for cycle `WaitPath G l l`.
2. **Epoch Fencing Token Safety**:
   Storage accepts write `(epoch, val)` iff `epoch ≥ currentFence`, advancing
   `currentFence := epoch`. Once a new leader with `e₂ > e₁` fences storage,
   no stale leader with epoch `e₁` can ever overwrite or commit, even after
   arbitrary subsequent writes.
3. **CALM Monotone Convergence (Join-Semilattice)**:
   A `JoinSemilattice` (`join` associative, commutative, idempotent) guarantees
   that folding/merging any permutation or duplicated delivery of messages
   converges to the exact same state.
4. **MPST Binary/Dual Session Types & Progress**:
   `SessionTy` (`endS`, `send T S`, `recv T S`) with `dual : SessionTy T → SessionTy T`,
   proving `dual_involutive`, `dual_session_preservation`, `dual_session_progress`,
   and `dual_session_termination`.
-/

namespace Gift06

/-! ============================================================================
SECTION 1: Canonical Lock-Ordering Deadlock Freedom
============================================================================ -/

section CanonicalLockOrdering

/-- Locks are canonically indexed by natural numbers with strict total order `<`. -/
abbrev LockId := Nat

/-- Threads are indexed by natural numbers. -/
abbrev ThreadId := Nat

/-- A wait-for graph over locks: `edge l₁ l₂` means some thread holds `l₁`
    and is blocked waiting to acquire `l₂`. -/
structure WaitGraph where
  edge : LockId → LockId → Prop

/-- Canonical lock-ordering discipline: a thread holding `l₁` may only wait for
    or acquire `l₂` if `l₁ < l₂`. -/
def CanonicalOrdered (G : WaitGraph) : Prop :=
  ∀ l₁ l₂ : LockId, G.edge l₁ l₂ → l₁ < l₂

/-- Non-empty wait-for path (length ≥ 1) from `l₁` to `l₂` in wait-for graph `G`. -/
inductive WaitPath (G : WaitGraph) : LockId → LockId → Prop where
  | single {l₁ l₂ : LockId} : G.edge l₁ l₂ → WaitPath G l₁ l₂
  | step {l₁ l₂ l₃ : LockId} : G.edge l₁ l₂ → WaitPath G l₂ l₃ → WaitPath G l₁ l₃

/-- Transitivity of non-empty wait-for paths. -/
theorem waitPath_trans {G : WaitGraph} {l₁ l₂ l₃ : LockId}
    (h₁ : WaitPath G l₁ l₂) (h₂ : WaitPath G l₂ l₃) : WaitPath G l₁ l₃ := by
  induction h₁ with
  | single e => exact WaitPath.step e h₂
  | step e _ ih => exact WaitPath.step e (ih h₂)

/-- Key invariant: every non-empty wait-for path in a canonically ordered lock graph
    strictly increases the lock index. -/
theorem waitPath_strict_lt {G : WaitGraph} (hOrd : CanonicalOrdered G)
    {l₁ l₂ : LockId} (hPath : WaitPath G l₁ l₂) : l₁ < l₂ := by
  induction hPath with
  | single e => exact hOrd _ _ e
  | step e _ ih => exact Nat.lt_trans (hOrd _ _ e) ih

/-- **Deadlock Freedom**: In any canonically ordered wait-for graph, no cycle
    `WaitPath G l l` of length ≥ 1 can exist. -/
theorem canonical_lock_deadlock_freedom (G : WaitGraph) (hOrd : CanonicalOrdered G)
    (l : LockId) : ¬ WaitPath G l l := by
  intro hCycle
  exact Nat.lt_irrefl l (waitPath_strict_lt hOrd hCycle)

/-- Asymmetry of wait-for paths under canonical lock ordering: mutual waiting is impossible. -/
theorem canonical_lock_waitPath_asymmetric (G : WaitGraph) (hOrd : CanonicalOrdered G)
    {l₁ l₂ : LockId} (h₁ : WaitPath G l₁ l₂) : ¬ WaitPath G l₂ l₁ := by
  intro h₂
  exact canonical_lock_deadlock_freedom G hOrd l₁ (waitPath_trans h₁ h₂)

/-- Concrete thread-lock system: each thread holds a set of locks and may wait for locks. -/
structure ThreadLockSystem where
  holds : ThreadId → LockId → Prop
  waits : ThreadId → LockId → Prop

/-- The induced lock wait-for graph of a thread-lock system. -/
def ThreadLockSystem.waitGraph (sys : ThreadLockSystem) : WaitGraph where
  edge l₁ l₂ := ∃ t : ThreadId, sys.holds t l₁ ∧ sys.waits t l₂

/-- Acquisition discipline on threads: a thread holding `l₁` may only wait for `l₂ > l₁`. -/
def ThreadLockSystem.CanonicalDiscipline (sys : ThreadLockSystem) : Prop :=
  ∀ (t : ThreadId) (l₁ l₂ : LockId), sys.holds t l₁ → sys.waits t l₂ → l₁ < l₂

/-- Thread-level deadlock freedom: canonical acquisition discipline guarantees
    no deadlock cycle in the induced lock wait-for graph. -/
theorem thread_system_deadlock_freedom (sys : ThreadLockSystem)
    (hDisc : sys.CanonicalDiscipline) (l : LockId) :
    ¬ WaitPath sys.waitGraph l l := by
  apply canonical_lock_deadlock_freedom sys.waitGraph
  intro l₁ l₂ ⟨t, hHolds, hWaits⟩
  exact hDisc t l₁ l₂ hHolds hWaits

end CanonicalLockOrdering


/-! ============================================================================
SECTION 2: Epoch Fencing Token Safety
============================================================================ -/

section EpochFencingTokenSafety

/-- Monotonically increasing leader epoch / fencing token. -/
abbrev Epoch := Nat

/-- A fenced write request carrying a leader's fencing token (`epoch`) and payload. -/
structure WriteReq (Val : Type) where
  epoch : Epoch
  val : Val
  deriving Repr, DecidableEq

/-- Storage node state protected by a monotonic high-water fencing token. -/
structure FencedStorage (Val : Type) where
  currentFence : Epoch
  data : Option Val
  deriving Repr, DecidableEq

/-- Apply a single fenced write request.
    Storage accepts `(epoch, val)` iff `epoch ≥ currentFence`, updating
    `currentFence := epoch` and `data := some val`. Otherwise it rejects the write
    and leaves storage completely unchanged. -/
def applyWrite {Val : Type} (s : FencedStorage Val) (w : WriteReq Val) :
    FencedStorage Val × Bool :=
  if w.epoch ≥ s.currentFence then
    ({ currentFence := w.epoch, data := some w.val }, true)
  else
    (s, false)

/-- Apply a sequence of write requests in order. -/
def applyWrites {Val : Type} (s : FencedStorage Val) (ws : List (WriteReq Val)) :
    FencedStorage Val :=
  ws.foldl (fun st w => (applyWrite st w).1) s

/-- Accepted write specification: when `w.epoch ≥ s.currentFence`, the write commits
    and updates `currentFence` to `w.epoch`. -/
theorem applyWrite_accept {Val : Type} (s : FencedStorage Val) (w : WriteReq Val)
    (h : w.epoch ≥ s.currentFence) :
    applyWrite s w = ({ currentFence := w.epoch, data := some w.val }, true) := by
  simp [applyWrite, h]

/-- Rejected write specification: when `w.epoch < s.currentFence`, the write is rejected
    and storage state (both `currentFence` and `data`) is completely preserved. -/
theorem applyWrite_reject {Val : Type} (s : FencedStorage Val) (w : WriteReq Val)
    (h : w.epoch < s.currentFence) :
    applyWrite s w = (s, false) := by
  have hNot : ¬ (w.epoch ≥ s.currentFence) := Nat.not_le.mpr h
  simp [applyWrite, hNot]

/-- Single-step fence monotonicity: `currentFence` never decreases. -/
theorem fence_monotonic_step {Val : Type} (s : FencedStorage Val) (w : WriteReq Val) :
    s.currentFence ≤ (applyWrite s w).1.currentFence := by
  unfold applyWrite
  split
  · rename_i h
    exact h
  · exact Nat.le_refl s.currentFence

/-- Multi-step fence monotonicity: `currentFence` never decreases across any trace of writes. -/
theorem fence_monotonic_trace {Val : Type} (s : FencedStorage Val) (ws : List (WriteReq Val)) :
    s.currentFence ≤ (applyWrites s ws).currentFence := by
  induction ws generalizing s with
  | nil => exact Nat.le_refl s.currentFence
  | cons w rest ih =>
    simp only [applyWrites, List.foldl]
    exact Nat.le_trans (fence_monotonic_step s w) (ih (applyWrite s w).1)

/-- **Epoch Fencing Token Safety**:
    Once a new leader with epoch `e₂ > e₁` successfully fences storage (with `e₂ ≥ s₀.currentFence`),
    after ANY subsequent sequence of writes `ws`, NO stale leader with epoch `e₁`
    can ever overwrite storage or commit. -/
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
  have hMono : (applyWrite s₀ ⟨e₂, v₂⟩).1.currentFence ≤
      (applyWrites (applyWrite s₀ ⟨e₂, v₂⟩).1 ws).currentFence :=
    fence_monotonic_trace (applyWrite s₀ ⟨e₂, v₂⟩).1 ws
  rw [hS1] at hMono
  have hStale : e₁ < (applyWrites (applyWrite s₀ ⟨e₂, v₂⟩).1 ws).currentFence :=
    Nat.lt_of_lt_of_le hNewer hMono
  exact applyWrite_reject _ ⟨e₁, v₁⟩ hStale

/-- Corollary: a stale leader write after fencing never alters stored data. -/
theorem stale_leader_cannot_overwrite_data {Val : Type}
    (s₀ : FencedStorage Val)
    (e₁ e₂ : Epoch) (v₁ v₂ : Val)
    (hNewer : e₂ > e₁)
    (hFenced : e₂ ≥ s₀.currentFence)
    (ws : List (WriteReq Val)) :
    let s₁ := (applyWrite s₀ ⟨e₂, v₂⟩).1
    let sAfter := applyWrites s₁ ws
    (applyWrite sAfter ⟨e₁, v₁⟩).1.data = sAfter.data ∧
    (applyWrite sAfter ⟨e₁, v₁⟩).2 = false := by
  dsimp only
  have h := epoch_fencing_token_safety s₀ e₁ e₂ v₁ v₂ hNewer hFenced ws
  rw [h]
  exact ⟨rfl, rfl⟩

end EpochFencingTokenSafety


/-! ============================================================================
SECTION 3: CALM Monotone Convergence (Join-Semilattice)
============================================================================ -/

section CalmConvergence

/-- A Join-Semilattice `(α, ⊔)` with associative, commutative, and idempotent `join`. -/
class JoinSemilattice (α : Type u) where
  join : α → α → α
  join_assoc : ∀ a b c : α, join (join a b) c = join a (join b c)
  join_comm : ∀ a b : α, join a b = join b a
  join_idem : ∀ a : α, join a a = a

infixl:65 " ⊔ " => JoinSemilattice.join

/-- Natural partial order induced by the join-semilattice: `a ≤ b` iff `a ⊔ b = b`. -/
def JoinSemilattice.le {α : Type u} [JoinSemilattice α] (a b : α) : Prop :=
  a ⊔ b = b

theorem join_le_refl {α : Type u} [JoinSemilattice α] (a : α) :
    JoinSemilattice.le a a :=
  JoinSemilattice.join_idem a

theorem join_le_antisymm {α : Type u} [JoinSemilattice α] {a b : α}
    (hab : JoinSemilattice.le a b) (hba : JoinSemilattice.le b a) : a = b := by
  unfold JoinSemilattice.le at hab hba
  rw [← hba, JoinSemilattice.join_comm, hab]

theorem join_le_trans {α : Type u} [JoinSemilattice α] {a b c : α}
    (hab : JoinSemilattice.le a b) (hbc : JoinSemilattice.le b c) :
    JoinSemilattice.le a c := by
  unfold JoinSemilattice.le at *
  rw [← hbc, ← JoinSemilattice.join_assoc, hab]

theorem le_join_left {α : Type u} [JoinSemilattice α] (a b : α) :
    JoinSemilattice.le a (a ⊔ b) := by
  unfold JoinSemilattice.le
  rw [← JoinSemilattice.join_assoc, JoinSemilattice.join_idem]

theorem le_join_right {α : Type u} [JoinSemilattice α] (a b : α) :
    JoinSemilattice.le b (a ⊔ b) := by
  rw [JoinSemilattice.join_comm]
  exact le_join_left b a

theorem join_lub {α : Type u} [JoinSemilattice α] {a b c : α}
    (hac : JoinSemilattice.le a c) (hbc : JoinSemilattice.le b c) :
    JoinSemilattice.le (a ⊔ b) c := by
  unfold JoinSemilattice.le at *
  rw [JoinSemilattice.join_assoc, hbc, hac]

/-- Fold/merge a stream of delivered messages into an initial lattice state. -/
def mergeAll {α : Type u} [JoinSemilattice α] (init : α) (msgs : List α) : α :=
  msgs.foldl JoinSemilattice.join init

/-- Helper: folding from `a ⊔ b` factors `a` outside the fold. -/
theorem mergeAll_init_join {α : Type u} [JoinSemilattice α]
    (a b : α) (msgs : List α) :
    mergeAll (a ⊔ b) msgs = a ⊔ mergeAll b msgs := by
  induction msgs generalizing b with
  | nil => rfl
  | cons m ms ih =>
    simp only [mergeAll, List.foldl]
    rw [JoinSemilattice.join_assoc]
    exact ih (b ⊔ m)

/-- Prepending a message equals joining it with the merged tail. -/
theorem mergeAll_cons_eq {α : Type u} [JoinSemilattice α]
    (init m : α) (ms : List α) :
    mergeAll init (m :: ms) = m ⊔ mergeAll init ms := by
  simp only [mergeAll, List.foldl]
  rw [JoinSemilattice.join_comm init m]
  exact mergeAll_init_join m init ms

/-- Monotonicity of `mergeAll`: the merged state is always `≥ init`. -/
theorem mergeAll_monotone_init {α : Type u} [JoinSemilattice α]
    (init : α) (msgs : List α) :
    JoinSemilattice.le init (mergeAll init msgs) := by
  induction msgs with
  | nil => exact join_le_refl init
  | cons m ms ih =>
    rw [mergeAll_cons_eq]
    exact join_le_trans ih (le_join_right m (mergeAll init ms))

/-- Every message present in `msgs` is dominated by `mergeAll init msgs`. -/
theorem mergeAll_mem_le {α : Type u} [JoinSemilattice α]
    (init m : α) (msgs : List α) (hMem : m ∈ msgs) :
    JoinSemilattice.le m (mergeAll init msgs) := by
  induction msgs with
  | nil => cases hMem
  | cons x xs ih =>
    rw [mergeAll_cons_eq]
    cases hMem with
    | head => exact le_join_left m (mergeAll init xs)
    | tail _ hTail =>
      exact join_le_trans (ih hTail) (le_join_right x (mergeAll init xs))

/-- Subset monotonicity: if every message in `xs` also appears in `ys`,
    then `mergeAll init xs ≤ mergeAll init ys`. -/
theorem mergeAll_subset_le {α : Type u} [JoinSemilattice α]
    (init : α) (xs ys : List α) (hSub : ∀ m, m ∈ xs → m ∈ ys) :
    JoinSemilattice.le (mergeAll init xs) (mergeAll init ys) := by
  induction xs with
  | nil => exact mergeAll_monotone_init init ys
  | cons x xs' ih =>
    rw [mergeAll_cons_eq]
    apply join_lub
    · exact mergeAll_mem_le init x ys (hSub x (List.Mem.head xs'))
    · exact ih (fun m hm => hSub m (List.Mem.tail x hm))

/-- **CALM Monotone Convergence (Order- and Duplicate-Independence)**:
    Any two message delivery streams `xs` and `ys` containing the same set of
    messages (in ANY order, with ANY amount of duplication) converge to the
    exact same lattice state. -/
theorem calm_convergence_same_set {α : Type u} [JoinSemilattice α]
    (init : α) (xs ys : List α) (hSame : ∀ m, m ∈ xs ↔ m ∈ ys) :
    mergeAll init xs = mergeAll init ys := by
  apply join_le_antisymm
  · exact mergeAll_subset_le init xs ys (fun m h => (hSame m).mp h)
  · exact mergeAll_subset_le init ys xs (fun m h => (hSame m).mpr h)

/-- Standard inductive list permutation relation. -/
inductive ListPerm {α : Type u} : List α → List α → Prop where
  | nil : ListPerm [] []
  | skip (x : α) {l₁ l₂ : List α} : ListPerm l₁ l₂ → ListPerm (x :: l₁) (x :: l₂)
  | swap (x y : α) (l : List α) : ListPerm (y :: x :: l) (x :: y :: l)
  | trans {l₁ l₂ l₃ : List α} : ListPerm l₁ l₂ → ListPerm l₂ l₃ → ListPerm l₁ l₃

/-- Permutations preserve membership. -/
theorem listPerm_mem_iff {α : Type u} {xs ys : List α} (hP : ListPerm xs ys) (m : α) :
    m ∈ xs ↔ m ∈ ys := by
  induction hP with
  | nil => exact Iff.rfl
  | skip x _ ih =>
    constructor
    · intro h
      cases h with
      | head => exact List.Mem.head _
      | tail _ h' => exact List.Mem.tail x (ih.mp h')
    · intro h
      cases h with
      | head => exact List.Mem.head _
      | tail _ h' => exact List.Mem.tail x (ih.mpr h')
  | swap x y l =>
    constructor
    · intro h
      cases h with
      | head => exact List.Mem.tail x (List.Mem.head l)
      | tail _ h' =>
        cases h' with
        | head => exact List.Mem.head (y :: l)
        | tail _ h'' => exact List.Mem.tail x (List.Mem.tail y h'')
    · intro h
      cases h with
      | head => exact List.Mem.tail y (List.Mem.head l)
      | tail _ h' =>
        cases h' with
        | head => exact List.Mem.head (x :: l)
        | tail _ h'' => exact List.Mem.tail y (List.Mem.tail x h'')
  | trans _ _ ih₁ ih₂ => exact Iff.trans ih₁ ih₂

/-- **CALM Permutation Convergence**: Folding any permutation of messages
    converges to the exact same state. -/
theorem calm_perm_convergence {α : Type u} [JoinSemilattice α]
    (init : α) {xs ys : List α} (hP : ListPerm xs ys) :
    mergeAll init xs = mergeAll init ys :=
  calm_convergence_same_set init xs ys (listPerm_mem_iff hP)

/-- **CALM Duplicate-Delivery Convergence**: Duplicating any delivered message
    leaves the converged state unchanged. -/
theorem calm_duplicate_convergence {α : Type u} [JoinSemilattice α]
    (init x : α) (xs : List α) :
    mergeAll init (x :: x :: xs) = mergeAll init (x :: xs) := by
  apply calm_convergence_same_set
  intro m
  constructor
  · intro h
    cases h with
    | head => exact List.Mem.head xs
    | tail _ h' => exact h'
  · intro h
    exact List.Mem.tail x h

/-- **CALM Replay-Delivery Convergence**: Replaying the entire message batch
    `xs ++ xs` converges to the exact same state as delivering `xs` once. -/
theorem calm_replay_convergence {α : Type u} [JoinSemilattice α]
    (init : α) (xs : List α) :
    mergeAll init (xs ++ xs) = mergeAll init xs := by
  apply calm_convergence_same_set
  intro m
  rw [List.mem_append]
  exact ⟨fun h => h.elim id id, fun h => Or.inl h⟩

/-- Concrete `JoinSemilattice` instance: `Nat` with `max` (e.g., logical clocks). -/
instance : JoinSemilattice Nat where
  join := Nat.max
  join_assoc a b c := Nat.max_assoc a b c
  join_comm a b := Nat.max_comm a b
  join_idem a := Nat.max_self a

end CalmConvergence


/-! ============================================================================
SECTION 4: MPST Binary/Dual Session Types & Dual Session Progress
============================================================================ -/

section MpstDualSession

/-- Binary session types parameterized by payload type `T`. -/
inductive SessionTy (T : Type) where
  | endS : SessionTy T
  | send : T → SessionTy T → SessionTy T
  | recv : T → SessionTy T → SessionTy T
  deriving Repr, DecidableEq

/-- Session duality: swaps every `send` with `recv` and preserves `endS`. -/
def dual {T : Type} : SessionTy T → SessionTy T
  | .endS => .endS
  | .send t s => .recv t (dual s)
  | .recv t s => .send t (dual s)

/-- **Duality is Involutive**: `dual (dual s) = s`. -/
theorem dual_involutive {T : Type} (s : SessionTy T) : dual (dual s) = s := by
  induction s with
  | endS => rfl
  | send t s ih => simp [dual, ih]
  | recv t s ih => simp [dual, ih]

/-- Relational duality predicate between two session endpoints. -/
def IsDual {T : Type} (s₁ s₂ : SessionTy T) : Prop :=
  s₂ = dual s₁

/-- Duality is symmetric: if `s₂` is dual to `s₁`, then `s₁` is dual to `s₂`. -/
theorem isDual_symm {T : Type} {s₁ s₂ : SessionTy T} (h : IsDual s₁ s₂) :
    IsDual s₂ s₁ := by
  unfold IsDual at *
  rw [h, dual_involutive]

/-- Synchronized send/recv reduction step between two dual endpoints,
    labeled by the exchanged payload type `t : T`. -/
inductive SessionStep {T : Type} :
    SessionTy T × SessionTy T → T → SessionTy T × SessionTy T → Prop where
  | sendRecv (t : T) (s₁ s₂ : SessionTy T) :
      SessionStep (.send t s₁, .recv t s₂) t (s₁, s₂)
  | recvSend (t : T) (s₁ s₂ : SessionTy T) :
      SessionStep (.recv t s₁, .send t s₂) t (s₁, s₂)

/-- Both endpoints have cleanly terminated. -/
def BothTerminated {T : Type} (cfg : SessionTy T × SessionTy T) : Prop :=
  cfg.1 = .endS ∧ cfg.2 = .endS

/-- **Dual Session Preservation**: Any synchronized send/recv step between
    dual endpoints preserves duality for their continuation session types. -/
theorem dual_session_preservation {T : Type}
    {s₁ s₂ s₁' s₂' : SessionTy T} {t : T}
    (hDual : IsDual s₁ s₂)
    (hStep : SessionStep (s₁, s₂) t (s₁', s₂')) :
    IsDual s₁' s₂' := by
  cases hStep with
  | sendRecv t s₁' s₂' =>
    unfold IsDual at hDual ⊢
    simp only [dual] at hDual
    cases hDual
    rfl
  | recvSend t s₁' s₂' =>
    unfold IsDual at hDual ⊢
    simp only [dual] at hDual
    cases hDual
    rfl

/-- **Dual Session Progress**: Dual endpoints NEVER get stuck — they always
    either both terminate (`endS`, `endS`) or match a synchronized `send`/`recv`
    reduction step whose continuations remain dual. -/
theorem dual_session_progress {T : Type} (s₁ s₂ : SessionTy T) (hDual : IsDual s₁ s₂) :
    BothTerminated (s₁, s₂) ∨
    ∃ (t : T) (s₁' s₂' : SessionTy T),
      SessionStep (s₁, s₂) t (s₁', s₂') ∧ IsDual s₁' s₂' := by
  unfold IsDual at hDual
  subst hDual
  cases s₁ with
  | endS =>
    exact Or.inl ⟨rfl, rfl⟩
  | send t s' =>
    exact Or.inr ⟨t, s', dual s', SessionStep.sendRecv t s' (dual s'), rfl⟩
  | recv t s' =>
    exact Or.inr ⟨t, s', dual s', SessionStep.recvSend t s' (dual s'), rfl⟩

/-- Multi-step synchronized session reduction with payload trace. -/
inductive SessionSteps {T : Type} :
    SessionTy T × SessionTy T → List T → SessionTy T × SessionTy T → Prop where
  | refl (cfg : SessionTy T × SessionTy T) : SessionSteps cfg [] cfg
  | step {cfg₁ cfg₂ cfg₃ : SessionTy T × SessionTy T} {t : T} {ts : List T} :
      SessionStep cfg₁ t cfg₂ →
      SessionSteps cfg₂ ts cfg₃ →
      SessionSteps cfg₁ (t :: ts) cfg₃

/-- **Dual Session Termination**: Every finite dual session pair `(s, dual s)`
    reduces cleanly to `(.endS, .endS)` with zero communication mismatch. -/
theorem dual_session_termination {T : Type} (s : SessionTy T) :
    ∃ ts : List T, SessionSteps (s, dual s) ts (.endS, .endS) := by
  induction s with
  | endS =>
    exact ⟨[], SessionSteps.refl (.endS, .endS)⟩
  | send t s' ih =>
    rcases ih with ⟨ts, hSteps⟩
    exact ⟨t :: ts, SessionSteps.step (SessionStep.sendRecv t s' (dual s')) hSteps⟩
  | recv t s' ih =>
    rcases ih with ⟨ts, hSteps⟩
    exact ⟨t :: ts, SessionSteps.step (SessionStep.recvSend t s' (dual s')) hSteps⟩

end MpstDualSession

end Gift06


/-! ============================================================================
AXIOM AUDIT (`#print axioms` for every major theorem)
============================================================================ -/

#print axioms Gift06.waitPath_strict_lt
#print axioms Gift06.canonical_lock_deadlock_freedom
#print axioms Gift06.canonical_lock_waitPath_asymmetric
#print axioms Gift06.thread_system_deadlock_freedom

#print axioms Gift06.fence_monotonic_step
#print axioms Gift06.fence_monotonic_trace
#print axioms Gift06.epoch_fencing_token_safety
#print axioms Gift06.stale_leader_cannot_overwrite_data

#print axioms Gift06.calm_convergence_same_set
#print axioms Gift06.calm_perm_convergence
#print axioms Gift06.calm_duplicate_convergence
#print axioms Gift06.calm_replay_convergence

#print axioms Gift06.dual_involutive
#print axioms Gift06.isDual_symm
#print axioms Gift06.dual_session_preservation
#print axioms Gift06.dual_session_progress
#print axioms Gift06.dual_session_termination
