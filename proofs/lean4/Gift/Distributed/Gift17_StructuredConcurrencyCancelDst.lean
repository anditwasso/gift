-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift17: Structured Concurrency, Nursery Cancellation, Race,
    and Deterministic Simulation (DST) -/

namespace Gift17

/-! ## SECTION 1: Core Structured Concurrency Types, Nursery, and Operations -/

abbrev TaskId := Nat
abbrev ResId := Nat

inductive TaskState where
  | running | completed | cancelled
  deriving DecidableEq, Repr, BEq

structure Task where
  id : TaskId
  state : TaskState
  heldResources : List ResId
  deriving DecidableEq, Repr, BEq

structure Nursery where
  nurseryId : Nat
  children : List Task
  heldResources : List ResId
  releasedResources : List ResId := []
  deriving DecidableEq, Repr, BEq

def cleanup (t : Task) : Task × List ResId :=
  ({ t with heldResources := [] }, t.heldResources.reverse)

def cancelTask (t : Task) : Task × List ResId :=
  match t.state with
  | .running => cleanup { t with state := .cancelled }
  | .completed => cleanup t
  | .cancelled => cleanup t

def cancelLoser (t : Task) : Task × List ResId :=
  cleanup { t with state := .cancelled }

def completeTask (t : Task) : Task × List ResId :=
  cleanup { t with state := .completed }

def joinTask (t : Task) : Task × List ResId :=
  match t.state with
  | .running => completeTask t
  | .completed => cleanup t
  | .cancelled => cleanup t

def spawnChild (n : Nursery) (t : Task) : Nursery :=
  { n with children := n.children ++ [t] }

def cancelChildren : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := cancelTask t
    let (ts', r2) := cancelChildren ts
    (t' :: ts', r1 ++ r2)

def joinChildren : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := joinTask t
    let (ts', r2) := joinChildren ts
    (t' :: ts', r1 ++ r2)

def cancelNursery (n : Nursery) : Nursery :=
  let (cs', childRel) := cancelChildren n.children
  { n with
    children := cs'
    heldResources := []
    releasedResources := n.releasedResources ++ childRel ++ n.heldResources.reverse }

def joinAll (n : Nursery) : Nursery :=
  let (cs', childRel) := joinChildren n.children
  { n with
    children := cs'
    heldResources := []
    releasedResources := n.releasedResources ++ childRel ++ n.heldResources.reverse }

def allTerminated (n : Nursery) : Prop :=
  ∀ t ∈ n.children, t.state ≠ .running

def allResourcesReleased (n : Nursery) : Prop :=
  n.heldResources = [] ∧ ∀ t ∈ n.children, t.heldResources = []

/-! ### Basic Task Finalization & Child-List Lemmas -/

theorem cleanup_idempotent (t : Task) :
    cleanup (cleanup t).1 = ((cleanup t).1, []) := by
  simp [cleanup]

theorem cancelTask_terminated (t : Task) :
    (cancelTask t).1.state ≠ .running := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelTask_releases_resources (t : Task) :
    (cancelTask t).1.heldResources = [] := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem joinTask_terminated (t : Task) :
    (joinTask t).1.state ≠ .running := by
  cases h : t.state <;> simp [joinTask, completeTask, cleanup, h]

theorem joinTask_releases_resources (t : Task) :
    (joinTask t).1.heldResources = [] := by
  cases h : t.state <;> simp [joinTask, completeTask, cleanup, h]

theorem cancelChildren_all_terminated (ts : List Task) :
    ∀ t ∈ (cancelChildren ts).1, t.state ≠ .running := by
  induction ts with
  | nil => simp [cancelChildren]
  | cons x _ ih =>
    intro t ht; simp only [cancelChildren] at ht
    exact (List.mem_cons.mp ht).elim (by rintro rfl; exact cancelTask_terminated x) (ih t)

theorem cancelChildren_all_resources_released (ts : List Task) :
    ∀ t ∈ (cancelChildren ts).1, t.heldResources = [] := by
  induction ts with
  | nil => simp [cancelChildren]
  | cons x _ ih =>
    intro t ht; simp only [cancelChildren] at ht
    exact (List.mem_cons.mp ht).elim (by rintro rfl; exact cancelTask_releases_resources x) (ih t)

theorem joinChildren_all_terminated (ts : List Task) :
    ∀ t ∈ (joinChildren ts).1, t.state ≠ .running := by
  induction ts with
  | nil => simp [joinChildren]
  | cons x _ ih =>
    intro t ht; simp only [joinChildren] at ht
    exact (List.mem_cons.mp ht).elim (by rintro rfl; exact joinTask_terminated x) (ih t)

theorem joinChildren_all_resources_released (ts : List Task) :
    ∀ t ∈ (joinChildren ts).1, t.heldResources = [] := by
  induction ts with
  | nil => simp [joinChildren]
  | cons x _ ih =>
    intro t ht; simp only [joinChildren] at ht
    exact (List.mem_cons.mp ht).elim (by rintro rfl; exact joinTask_releases_resources x) (ih t)

/-! ### Core Nursery Safety Theorems -/

theorem nursery_zero_orphan_tasks (n : Nursery) :
    allTerminated (joinAll n) :=
  joinChildren_all_terminated n.children

theorem cancel_releases_all_resources (n : Nursery) :
    allResourcesReleased (cancelNursery n) :=
  ⟨rfl, cancelChildren_all_resources_released n.children⟩

theorem cancelNursery_zero_orphan_tasks (n : Nursery) :
    allTerminated (cancelNursery n) :=
  cancelChildren_all_terminated n.children

theorem joinAll_releases_all_resources (n : Nursery) :
    allResourcesReleased (joinAll n) :=
  ⟨rfl, joinChildren_all_resources_released n.children⟩

/-! ## SECTION 2: Hierarchical Structured Nursery Tree (Arbitrary Nesting Depth) -/

inductive NurseryTree where
  | node (nurseryId : Nat) (tasks : List Task) (heldResources : List ResId)
         (subNurseries : List NurseryTree)
  deriving Repr

namespace NurseryTree

def cancelTree : NurseryTree → NurseryTree
  | .node nid ts _res subs => .node nid (cancelChildren ts).1 [] (subs.map cancelTree)

def joinTree : NurseryTree → NurseryTree
  | .node nid ts _res subs => .node nid (joinChildren ts).1 [] (subs.map joinTree)

inductive AllTerminated : NurseryTree → Prop where
  | node {nid ts res subs}
      (htasks : ∀ t ∈ ts, t.state ≠ .running)
      (hsubs : ∀ sub ∈ subs, AllTerminated sub) :
      AllTerminated (.node nid ts res subs)

inductive AllResourcesReleased : NurseryTree → Prop where
  | node {nid ts res subs}
      (hres : res = [])
      (htasks : ∀ t ∈ ts, t.heldResources = [])
      (hsubs : ∀ sub ∈ subs, AllResourcesReleased sub) :
      AllResourcesReleased (.node nid ts res subs)

end NurseryTree

theorem nurseryTree_joinTree_zero_orphans :
    ∀ (tr : NurseryTree), NurseryTree.AllTerminated tr.joinTree
  | .node _ ts _ _ => by
    simp only [NurseryTree.joinTree]
    apply NurseryTree.AllTerminated.node (joinChildren_all_terminated ts)
    intro _ h
    rcases List.mem_map.mp h with ⟨s, _, rfl⟩
    exact nurseryTree_joinTree_zero_orphans s

theorem nurseryTree_cancelTree_releases_all :
    ∀ (tr : NurseryTree), NurseryTree.AllResourcesReleased tr.cancelTree
  | .node _ ts _ _ => by
    simp only [NurseryTree.cancelTree]
    apply NurseryTree.AllResourcesReleased.node rfl (cancelChildren_all_resources_released ts)
    intro _ h
    rcases List.mem_map.mp h with ⟨s, _, rfl⟩
    exact nurseryTree_cancelTree_releases_all s

theorem nurseryTree_joinTree_releases_all :
    ∀ (tr : NurseryTree), NurseryTree.AllResourcesReleased tr.joinTree
  | .node _ ts _ _ => by
    simp only [NurseryTree.joinTree]
    apply NurseryTree.AllResourcesReleased.node rfl (joinChildren_all_resources_released ts)
    intro _ h
    rcases List.mem_map.mp h with ⟨s, _, rfl⟩
    exact nurseryTree_joinTree_releases_all s

theorem nurseryTree_cancelTree_zero_orphans :
    ∀ (tr : NurseryTree), NurseryTree.AllTerminated tr.cancelTree
  | .node _ ts _ _ => by
    simp only [NurseryTree.cancelTree]
    apply NurseryTree.AllTerminated.node (cancelChildren_all_terminated ts)
    intro _ h
    rcases List.mem_map.mp h with ⟨s, _, rfl⟩
    exact nurseryTree_cancelTree_zero_orphans s

/-! ## SECTION 3: Linear Resource Conservation & Disjoint Ownership (Zero Double-Free) -/

def allChildResources : List Task → List ResId
  | [] => []
  | t :: ts => t.heldResources ++ allChildResources ts

def countChildResources (ts : List Task) : Nat :=
  (allChildResources ts).length

inductive NoDup : List ResId → Prop where
  | nil : NoDup []
  | cons {x : ResId} {xs : List ResId} (hnot : x ∉ xs) (hxs : NoDup xs) : NoDup (x :: xs)

theorem noDup_append_iff {l₁ l₂ : List ResId} :
    NoDup (l₁ ++ l₂) ↔ NoDup l₁ ∧ NoDup l₂ ∧ ∀ x ∈ l₁, x ∉ l₂ := by
  induction l₁ with
  | nil => simp [NoDup.nil]
  | cons a as ih =>
    constructor
    · intro h
      cases h with
      | cons hnot hrest =>
        have ⟨h1, h2, hd⟩ := ih.mp hrest
        refine ⟨.cons (fun m => hnot (List.mem_append_left l₂ m)) h1, h2, fun x hx => ?_⟩
        exact (List.mem_cons.mp hx).elim
          (by rintro rfl m; exact hnot (List.mem_append_right as m))
          (hd x)
    · rintro ⟨h1, h2, hd⟩
      cases h1 with
      | cons hnot1 h1rest =>
        exact .cons (fun m => (List.mem_append.mp m).elim hnot1 (hd a (List.mem_cons_self ..)))
          (ih.mpr ⟨h1rest, h2, fun x hx => hd x (List.mem_cons_of_mem a hx)⟩)

theorem noDup_reverse {l : List ResId} (h : NoDup l) : NoDup l.reverse := by
  induction l with
  | nil => exact .nil
  | cons _ _ ih =>
    cases h with
    | cons hnot hrest =>
      rw [List.reverse_cons]
      exact noDup_append_iff.mpr ⟨ih hrest, .cons (by simp) .nil, fun x hx hxa => by
        simp only [List.mem_singleton] at hxa; subst hxa; exact hnot (List.mem_reverse.mp hx)⟩

theorem cancelTask_released_eq (t : Task) :
    (cancelTask t).2 = t.heldResources.reverse := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelChildren_released_length (ts : List Task) :
    (cancelChildren ts).2.length = (allChildResources ts).length := by
  induction ts with
  | nil => rfl
  | cons x xs ih => simp [cancelChildren, allChildResources, cancelTask_released_eq, ih]

theorem cancelNursery_resource_count_conservation (n : Nursery) :
    (cancelNursery n).releasedResources.length =
      n.releasedResources.length + countChildResources n.children + n.heldResources.length := by
  simp [cancelNursery, countChildResources, cancelChildren_released_length, Nat.add_assoc]

theorem mem_cancelChildren_released_iff (ts : List Task) (r : ResId) :
    r ∈ (cancelChildren ts).2 ↔ r ∈ allChildResources ts := by
  induction ts with
  | nil => simp [cancelChildren, allChildResources]
  | cons x xs ih => simp [cancelChildren, allChildResources, cancelTask_released_eq, ih]

theorem cancelNursery_every_held_released (n : Nursery) (r : ResId) :
    (r ∈ n.heldResources ∨ r ∈ allChildResources n.children) →
      r ∈ (cancelNursery n).releasedResources := by
  intro h
  simp only [cancelNursery, List.mem_append, List.mem_reverse, mem_cancelChildren_released_iff]
  exact h.elim Or.inr (Or.inl ∘ Or.inr)

theorem cancelChildren_released_noDup (ts : List Task)
    (h : NoDup (allChildResources ts)) : NoDup (cancelChildren ts).2 := by
  induction ts with
  | nil => exact .nil
  | cons x xs ih =>
    have ⟨hx, hxs, hd⟩ := noDup_append_iff.mp h
    simp only [cancelChildren, cancelTask_released_eq]
    exact noDup_append_iff.mpr ⟨noDup_reverse hx, ih hxs, fun r hr hm =>
      hd r (List.mem_reverse.mp hr) ((mem_cancelChildren_released_iff xs r).mp hm)⟩

theorem disjoint_cancel_no_double_release (n : Nursery)
    (hdisj : NoDup (n.releasedResources ++ allChildResources n.children ++ n.heldResources)) :
    NoDup (cancelNursery n).releasedResources := by
  simp only [cancelNursery]
  have ⟨h12, h3, hd12_3⟩ := noDup_append_iff.mp hdisj
  have ⟨h1, h2, hd1_2⟩ := noDup_append_iff.mp h12
  exact noDup_append_iff.mpr
    ⟨noDup_append_iff.mpr ⟨h1, cancelChildren_released_noDup n.children h2,
       fun r hr1 hr2 => hd1_2 r hr1 ((mem_cancelChildren_released_iff n.children r).mp hr2)⟩,
     noDup_reverse h3,
     fun r hr12 hr3 => (List.mem_append.mp hr12).elim
       (fun hr1 => hd12_3 r (List.mem_append_left _ hr1) (List.mem_reverse.mp hr3))
       (fun hr2 =>
         hd12_3 r (List.mem_append_right _ ((mem_cancelChildren_released_iff n.children r).mp hr2))
           (List.mem_reverse.mp hr3))⟩

/-! ## SECTION 4: Structured `race` Combinator & Loser Cancellation -/

def raceChildren (winnerId : TaskId) : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := if t.id == winnerId then completeTask t else cancelLoser t
    let (ts', r2) := raceChildren winnerId ts
    (t' :: ts', r1 ++ r2)

def race (n : Nursery) (winnerId : TaskId) : Nursery :=
  let (cs', childRel) := raceChildren winnerId n.children
  { n with
    children := cs'
    heldResources := []
    releasedResources := n.releasedResources ++ childRel ++ n.heldResources.reverse }

theorem raceChildren_losers_cancelled (winnerId : TaskId) (ts : List Task) :
    ∀ t ∈ (raceChildren winnerId ts).1, t.id ≠ winnerId →
      t.state = .cancelled ∧ t.heldResources = [] := by
  induction ts with
  | nil => simp [raceChildren]
  | cons x _ ih =>
    intro t ht hne; simp only [raceChildren] at ht
    by_cases hwin : x.id == winnerId
    · simp only [hwin, ↓reduceIte] at ht
      exact (List.mem_cons.mp ht).elim
        (by
          rintro rfl
          exact absurd (by simpa [completeTask, cleanup] using beq_iff_eq.mp hwin) hne)
        (fun hm => ih t hm hne)
    · simp only [hwin, Bool.false_eq_true, ↓reduceIte] at ht
      exact (List.mem_cons.mp ht).elim
        (by rintro rfl; simp [cancelLoser, cleanup])
        (fun hm => ih t hm hne)

theorem raceChildren_winner_completed (winnerId : TaskId) (ts : List Task) :
    ∀ t ∈ (raceChildren winnerId ts).1, t.id = winnerId →
      t.state = .completed ∧ t.heldResources = [] := by
  induction ts with
  | nil => simp [raceChildren]
  | cons x _ ih =>
    intro t ht heq; simp only [raceChildren] at ht
    by_cases hwin : x.id == winnerId
    · simp only [hwin, ↓reduceIte] at ht
      exact (List.mem_cons.mp ht).elim
        (by rintro rfl; simp [completeTask, cleanup])
        (fun hm => ih t hm heq)
    · simp only [hwin, Bool.false_eq_true, ↓reduceIte] at ht
      exact (List.mem_cons.mp ht).elim
        (by rintro rfl; exact absurd (beq_iff_eq.mpr heq) hwin)
        (fun hm => ih t hm heq)

theorem race_cancels_losers (n : Nursery) (winnerId : TaskId) :
    ∀ t ∈ (race n winnerId).children, t.id ≠ winnerId →
      t.state = .cancelled ∧ t.heldResources = [] :=
  raceChildren_losers_cancelled winnerId n.children

theorem race_winner_completed (n : Nursery) (winnerId : TaskId) :
    ∀ t ∈ (race n winnerId).children, t.id = winnerId →
      t.state = .completed ∧ t.heldResources = [] :=
  raceChildren_winner_completed winnerId n.children

theorem race_zero_orphan_tasks (n : Nursery) (winnerId : TaskId) :
    allTerminated (race n winnerId) := by
  intro t ht; by_cases h : t.id = winnerId
  · rw [(race_winner_completed n winnerId t ht h).1]; decide
  · rw [(race_cancels_losers n winnerId t ht h).1]; decide

theorem race_releases_all_resources (n : Nursery) (winnerId : TaskId) :
    allResourcesReleased (race n winnerId) :=
  ⟨rfl, fun t ht => by
    by_cases h : t.id = winnerId
    · exact (race_winner_completed n winnerId t ht h).2
    · exact (race_cancels_losers n winnerId t ht h).2⟩

/-! ## SECTION 5: Deterministic Simulation Engine (DST) & Tier 2 Parity -/

inductive EventPriority where
  | pCancel | pCompletion | pTimer | pSpawn | pPoolWake
  deriving DecidableEq, Repr, BEq

def EventPriority.rank : EventPriority → Nat
  | .pCancel => 0
  | .pCompletion => 1
  | .pTimer => 2
  | .pSpawn => 3
  | .pPoolWake => 4

inductive EventKind where
  | spawn | step | complete | cancel | cleanup | timer | idle
  deriving DecidableEq, Repr, BEq

structure Event where
  vtime : Nat
  seqNo : Nat
  priority : EventPriority
  taskId : TaskId
  kind : EventKind
  deriving DecidableEq, Repr, BEq

def nextSeed (s : UInt64) : UInt64 :=
  let z1 := s + 0x9e3779b97f4a7c15
  let z2 := (z1 ^^^ (z1 >>> 30)) * 0xbf58476d1ce4e5b9
  let z3 := (z2 ^^^ (z2 >>> 27)) * 0x94d049bb133111eb
  z3 ^^^ (z3 >>> 31)

def tickDelta (s : UInt64) : Nat :=
  (s.toNat % 5) + 1

structure SimState where
  seed : UInt64
  vtime : Nat
  seqNo : Nat
  nursery : Nursery
  deriving DecidableEq, Repr

def runnableTasks (s : SimState) : List Task :=
  s.nursery.children.filter (fun t => t.state == .running)

def pickNext (s : SimState) : TaskId :=
  match runnableTasks s with
  | [] => 0
  | r :: rs =>
    let q := r :: rs
    (q.getD (s.seed.toNat % q.length) r).id

def updateTaskById (tid : TaskId) (f : Task → Task × List ResId) :
    List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    if t.id == tid then
      let (t', r) := f t
      (t' :: ts, r)
    else
      let (ts', r) := updateTaskById tid f ts
      (t :: ts', r)

def dstStepBranch (s : SimState) (s' : UInt64) (vt' : Nat) (runnable : List Task) (branch : Nat) :
    SimState × Event :=
  match runnable with
  | [] =>
    ({ s with seed := s', vtime := vt', seqNo := s.seqNo + 1 },
     ⟨vt', s.seqNo, .pTimer, 0, .idle⟩)
  | _ :: _ =>
    let tid := pickNext s
    match branch with
    | 0 =>
      let (cs', rel) := updateTaskById tid completeTask s.nursery.children
      let n' := { s.nursery with
        children := cs'
        releasedResources := s.nursery.releasedResources ++ rel }
      ({ seed := s', vtime := vt', seqNo := s.seqNo + 1, nursery := n' },
       ⟨vt', s.seqNo, .pCompletion, tid, .complete⟩)
    | 1 =>
      let (cs', rel) := updateTaskById tid cancelTask s.nursery.children
      let n' := { s.nursery with
        children := cs'
        releasedResources := s.nursery.releasedResources ++ rel }
      ({ seed := s', vtime := vt', seqNo := s.seqNo + 1, nursery := n' },
       ⟨vt', s.seqNo, .pCancel, tid, .cancel⟩)
    | _ =>
      ({ s with seed := s', vtime := vt', seqNo := s.seqNo + 1 },
       ⟨vt', s.seqNo, .pPoolWake, tid, .step⟩)

def dstStep (s : SimState) : SimState × Event :=
  let s' := nextSeed s.seed
  dstStepBranch s s' (s.vtime + tickDelta s') (runnableTasks s) (s'.toNat % 3)

def dstRunState : Nat → SimState → SimState × List Event
  | 0, s => (s, [])
  | fuel + 1, s =>
    let (s1, ev) := dstStep s
    let (sf, evs) := dstRunState fuel s1
    (sf, ev :: evs)

def dstRun (fuel : Nat) (init : SimState) : List Event :=
  (dstRunState fuel init).2

/-! ### DST Determinism & Virtual-Clock Monotonicity Theorems -/

theorem dst_seed_determinism (fuel : Nat) (s₁ s₂ : SimState) (h : s₁ = s₂) :
    dstRun fuel s₁ = dstRun fuel s₂ := by
  subst h; rfl

theorem tickDelta_pos (seed : UInt64) : 0 < tickDelta seed := by
  unfold tickDelta; omega

theorem dstStepBranch_vtime (s : SimState) (s' : UInt64) (vt' : Nat)
    (runnable : List Task) (branch : Nat) :
    (dstStepBranch s s' vt' runnable branch).1.vtime = vt' := by
  cases runnable with
  | nil => rfl
  | cons _ _ =>
    cases branch with
    | zero => rfl
    | succ b => cases b <;> rfl

theorem dstStepBranch_event_vtime (s : SimState) (s' : UInt64) (vt' : Nat)
    (runnable : List Task) (branch : Nat) :
    (dstStepBranch s s' vt' runnable branch).2.vtime = vt' := by
  cases runnable with
  | nil => rfl
  | cons _ _ =>
    cases branch with
    | zero => rfl
    | succ b => cases b <;> rfl

theorem dstStepBranch_seqNo (s : SimState) (s' : UInt64) (vt' : Nat)
    (runnable : List Task) (branch : Nat) :
    (dstStepBranch s s' vt' runnable branch).1.seqNo = s.seqNo + 1 := by
  cases runnable with
  | nil => rfl
  | cons _ _ =>
    cases branch with
    | zero => rfl
    | succ b => cases b <;> rfl

theorem dstStep_vtime_eq (s : SimState) :
    (dstStep s).1.vtime = s.vtime + tickDelta (nextSeed s.seed) :=
  dstStepBranch_vtime s (nextSeed s.seed) (s.vtime + tickDelta (nextSeed s.seed))
    (runnableTasks s) ((nextSeed s.seed).toNat % 3)

theorem dstStep_vtime_strict_mono (s : SimState) :
    s.vtime < (dstStep s).1.vtime := by
  rw [dstStep_vtime_eq]; have := tickDelta_pos (nextSeed s.seed); omega

theorem dstStep_event_vtime (s : SimState) :
    (dstStep s).2.vtime = (dstStep s).1.vtime := by
  unfold dstStep; rw [dstStepBranch_event_vtime, dstStepBranch_vtime]

theorem vtime_monotone (fuel : Nat) (s : SimState) :
    s.vtime ≤ (dstRunState fuel s).1.vtime := by
  induction fuel generalizing s with
  | zero => exact Nat.le_refl _
  | succ _ ih =>
    simp only [dstRunState]
    exact Nat.le_trans (Nat.le_of_lt (dstStep_vtime_strict_mono s)) (ih (dstStep s).1)

inductive TraceVTimeMono : List Event → Prop where
  | nil : TraceVTimeMono []
  | single (e : Event) : TraceVTimeMono [e]
  | cons {e₁ e₂ : Event} {es : List Event}
      (hle : e₁.vtime < e₂.vtime)
      (hrest : TraceVTimeMono (e₂ :: es)) :
      TraceVTimeMono (e₁ :: e₂ :: es)

theorem dstRun_zero (s : SimState) : dstRun 0 s = [] := rfl

theorem dstRun_succ (k : Nat) (s : SimState) :
    dstRun (k + 1) s = (dstStep s).2 :: dstRun k (dstStep s).1 := rfl

theorem vtime_trace_monotone (fuel : Nat) (s : SimState) :
    TraceVTimeMono (dstRun fuel s) := by
  induction fuel generalizing s with
  | zero => exact .nil
  | succ k ih =>
    cases k with
    | zero => exact .single (dstStep s).2
    | succ _ =>
      have hih := ih (dstStep s).1
      rw [dstRun_succ] at hih
      rw [dstRun_succ, dstRun_succ]
      exact .cons
        (by rw [dstStep_event_vtime, dstStep_event_vtime]; exact dstStep_vtime_strict_mono _)
        hih

theorem seqNo_monotone (fuel : Nat) (s : SimState) :
    (dstRunState fuel s).1.seqNo = s.seqNo + fuel := by
  induction fuel generalizing s with
  | zero => simp [dstRunState]
  | succ _ ih =>
    simp only [dstRunState]
    rw [ih (dstStep s).1]; unfold dstStep; rw [dstStepBranch_seqNo]; omega

theorem dst_completion_beats_timer :
    EventPriority.rank .pCompletion < EventPriority.rank .pTimer := by
  decide

theorem dst_cancel_highest_priority (p : EventPriority) (h : p ≠ .pCancel) :
    EventPriority.rank .pCancel < EventPriority.rank p := by
  cases p <;> simp [EventPriority.rank] at h ⊢

end Gift17
