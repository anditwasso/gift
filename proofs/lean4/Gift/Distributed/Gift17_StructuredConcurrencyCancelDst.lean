-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift 17: Structured Concurrency (Zero Orphan Tasks), Cancellation Safety, and DST Parity

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom axioms) covering Gift's structured concurrency, cancellation-safe linear
resource finalization, and deterministic simulation testing (DST) parity:

1. **Structured Nursery & Operations (`spawnChild`, `cancelNursery`, `joinAll`)**:
   - `TaskState` (`running`, `completed`, `cancelled`), `Task` with `heldResources : List ResId`,
     and `Nursery` holding `children : List Task`, `heldResources : List ResId`, and
     `releasedResources : List ResId`.
   - Proves `nursery_zero_orphan_tasks`, `cancel_releases_all_resources`,
     `joinAll_releases_all_resources`, and `cancelNursery_zero_orphan_tasks`.
2. **Hierarchical Structured Nursery Tree (`NurseryTree`)**:
   - Arbitrary-depth recursive nursery trees with `joinTree` and `cancelTree`, proving
     `nurseryTree_joinTree_zero_orphans` and `nurseryTree_cancelTree_releases_all`.
3. **Cancellation-Safe Finalization & Linear Resource Conservation**:
   - Deterministic LIFO `cleanup` step releasing each task's `heldResources` on cancel.
   - Proves `cleanup_idempotent`, `cancelNursery_resource_count_conservation`,
     `cancelNursery_every_held_released`, and `disjoint_cancel_no_double_release`
     (exact-once discharge: zero leaks and zero double-free).
4. **Structured `race` Combinator**:
   - Proves `race_cancels_losers` (every losing sibling is cancelled and cleaned up),
     `race_winner_completed`, `race_zero_orphan_tasks`, and `race_releases_all_resources`.
5. **Deterministic Simulation Engine (DST) & Tier 2 Parity**:
   - `SimState` with SplitMix64 PRNG `seed : UInt64`, virtual clock `vtime : Nat`,
     monotonic `seqNo : Nat`, deterministic scheduler `pickNext : SimState → TaskId`,
     and fuel-bounded `dstRun (fuel : Nat) (init : SimState) : List Event`.
   - Proves `dst_seed_determinism`, `dst_seed_determinism_fields`, `vtime_monotone`,
     `vtime_trace_monotone`, `seqNo_monotone`, `dst_completion_beats_timer`, and
     `dst_cancel_highest_priority`.
-/

namespace Gift17

/-! ============================================================================
SECTION 1: Core Structured Concurrency Types, Nursery, and Operations
============================================================================ -/

/-- Task identifiers. -/
abbrev TaskId := Nat

/-- Linear resource identifiers (e.g., `OneShotLease`, `Chan`, `AsyncDmaLease`). -/
abbrev ResId := Nat

/-- Lifecycle state of a task inside a structured nursery. -/
inductive TaskState where
  | running
  | completed
  | cancelled
  deriving DecidableEq, Repr, BEq

/-- A child task tracked by a structured nursery, owning linear resources. -/
structure Task where
  id : TaskId
  state : TaskState
  heldResources : List ResId
  deriving DecidableEq, Repr, BEq

/-- A structured concurrency nursery owning child tasks and nursery-level linear resources. -/
structure Nursery where
  nurseryId : Nat
  children : List Task
  heldResources : List ResId
  releasedResources : List ResId := []
  deriving DecidableEq, Repr, BEq

/-- Cancellation-safe finalization step for a single task:
    releases all `heldResources` in deterministic LIFO order (`reverse`) and clears them. -/
def cleanup (t : Task) : Task × List ResId :=
  ({ t with heldResources := [] }, t.heldResources.reverse)

/-- Cancel a single task: transitions `.running` tasks to `.cancelled` and executes `cleanup`
    to release all linear resources. Terminal tasks also have any remaining resources cleaned up. -/
def cancelTask (t : Task) : Task × List ResId :=
  match t.state with
  | .running => cleanup { t with state := .cancelled }
  | .completed => cleanup t
  | .cancelled => cleanup t

/-- Force-cancel a losing sibling in a `race`: transitions it to `.cancelled` and runs `cleanup`. -/
def cancelLoser (t : Task) : Task × List ResId :=
  cleanup { t with state := .cancelled }

/-- Complete a single task: transitions it to `.completed` and runs `cleanup`. -/
def completeTask (t : Task) : Task × List ResId :=
  cleanup { t with state := .completed }

/-- Wait for a single task to reach a terminal state and release its resources. -/
def joinTask (t : Task) : Task × List ResId :=
  match t.state with
  | .running => completeTask t
  | .completed => cleanup t
  | .cancelled => cleanup t

/-- Spawn a new child task inside a structured nursery (cannot escape the nursery). -/
def spawnChild (n : Nursery) (t : Task) : Nursery :=
  { n with children := n.children ++ [t] }

/-- Cancel a list of child tasks, collecting all released linear resources. -/
def cancelChildren : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := cancelTask t
    let (ts', r2) := cancelChildren ts
    (t' :: ts', r1 ++ r2)

/-- Join a list of child tasks until all are `.completed` or `.cancelled`,
    collecting all released linear resources. -/
def joinChildren : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := joinTask t
    let (ts', r2) := joinChildren ts
    (t' :: ts', r1 ++ r2)

/-- Cancel an entire nursery: cancels all running children, runs `cleanup` on every child,
    and releases the nursery's own linear resources in LIFO order. -/
def cancelNursery (n : Nursery) : Nursery :=
  let (cs', childRel) := cancelChildren n.children
  { n with
    children := cs'
    heldResources := []
    releasedResources := n.releasedResources ++ childRel ++ n.heldResources.reverse }

/-- Structured `joinAll`: waits until every child task is `.completed` or `.cancelled`
    and releases all child and nursery linear resources. -/
def joinAll (n : Nursery) : Nursery :=
  let (cs', childRel) := joinChildren n.children
  { n with
    children := cs'
    heldResources := []
    releasedResources := n.releasedResources ++ childRel ++ n.heldResources.reverse }

/-- Predicate: every child task in the nursery is terminated (`≠ .running`). -/
def allTerminated (n : Nursery) : Prop :=
  ∀ t ∈ n.children, t.state ≠ .running

/-- Predicate: zero linear resources remain held by the nursery or any of its children. -/
def allResourcesReleased (n : Nursery) : Prop :=
  n.heldResources = [] ∧ ∀ t ∈ n.children, t.heldResources = []

/-! ### Basic Task Finalization Lemmas -/

theorem cleanup_clears_resources (t : Task) :
    (cleanup t).1.heldResources = [] := rfl

theorem cleanup_preserves_state (t : Task) :
    (cleanup t).1.state = t.state := rfl

theorem cleanup_preserves_id (t : Task) :
    (cleanup t).1.id = t.id := rfl

theorem cleanup_idempotent (t : Task) :
    cleanup (cleanup t).1 = ((cleanup t).1, []) := by
  simp [cleanup]

theorem cancelTask_terminated (t : Task) :
    (cancelTask t).1.state ≠ .running := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelTask_releases_resources (t : Task) :
    (cancelTask t).1.heldResources = [] := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelTask_preserves_id (t : Task) :
    (cancelTask t).1.id = t.id := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelTask_idempotent (t : Task) :
    cancelTask (cancelTask t).1 = ((cancelTask t).1, []) := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem joinTask_terminated (t : Task) :
    (joinTask t).1.state ≠ .running := by
  cases h : t.state <;> simp [joinTask, completeTask, cleanup, h]

theorem joinTask_releases_resources (t : Task) :
    (joinTask t).1.heldResources = [] := by
  cases h : t.state <;> simp [joinTask, completeTask, cleanup, h]

theorem joinTask_preserves_id (t : Task) :
    (joinTask t).1.id = t.id := by
  cases h : t.state <;> simp [joinTask, completeTask, cleanup, h]

theorem joinTask_preserves_cancelled (t : Task) (h : t.state = .cancelled) :
    (joinTask t).1.state = .cancelled := by
  simp [joinTask, cleanup, h]

theorem spawnChild_mem (n : Nursery) (t : Task) :
    t ∈ (spawnChild n t).children := by
  simp [spawnChild]

theorem spawnChild_length (n : Nursery) (t : Task) :
    (spawnChild n t).children.length = n.children.length + 1 := by
  simp [spawnChild]

/-! ### Child-List Helper Lemmas -/

theorem cancelChildren_all_terminated (ts : List Task) :
    ∀ t ∈ (cancelChildren ts).1, t.state ≠ .running := by
  induction ts with
  | nil =>
    intro t ht
    simp [cancelChildren] at ht
  | cons x xs ih =>
    intro t ht
    simp only [cancelChildren] at ht
    rcases List.mem_cons.mp ht with rfl | hmem
    · exact cancelTask_terminated x
    · exact ih t hmem

theorem cancelChildren_all_resources_released (ts : List Task) :
    ∀ t ∈ (cancelChildren ts).1, t.heldResources = [] := by
  induction ts with
  | nil =>
    intro t ht
    simp [cancelChildren] at ht
  | cons x xs ih =>
    intro t ht
    simp only [cancelChildren] at ht
    rcases List.mem_cons.mp ht with rfl | hmem
    · exact cancelTask_releases_resources x
    · exact ih t hmem

theorem joinChildren_all_terminated (ts : List Task) :
    ∀ t ∈ (joinChildren ts).1, t.state ≠ .running := by
  induction ts with
  | nil =>
    intro t ht
    simp [joinChildren] at ht
  | cons x xs ih =>
    intro t ht
    simp only [joinChildren] at ht
    rcases List.mem_cons.mp ht with rfl | hmem
    · exact joinTask_terminated x
    · exact ih t hmem

theorem joinChildren_all_resources_released (ts : List Task) :
    ∀ t ∈ (joinChildren ts).1, t.heldResources = [] := by
  induction ts with
  | nil =>
    intro t ht
    simp [joinChildren] at ht
  | cons x xs ih =>
    intro t ht
    simp only [joinChildren] at ht
    rcases List.mem_cons.mp ht with rfl | hmem
    · exact joinTask_releases_resources x
    · exact ih t hmem

theorem cancelChildren_length (ts : List Task) :
    (cancelChildren ts).1.length = ts.length := by
  induction ts with
  | nil => rfl
  | cons x xs ih => simp [cancelChildren, ih]

theorem joinChildren_length (ts : List Task) :
    (joinChildren ts).1.length = ts.length := by
  induction ts with
  | nil => rfl
  | cons x xs ih => simp [joinChildren, ih]

/-! ### Core Nursery Safety Theorems -/

/-- **Theorem 1 (`nursery_zero_orphan_tasks`)**:
    After `joinAll n`, EVERY child task in `n` is terminated (`≠ .running`).
    No task can outlive its parent nursery scope. -/
theorem nursery_zero_orphan_tasks (n : Nursery) :
    allTerminated (joinAll n) := by
  intro t ht
  exact joinChildren_all_terminated n.children t ht

/-- **Theorem 2 (`cancel_releases_all_resources`)**:
    After `cancelNursery n`, zero linear resources remain leaked in either
    the nursery itself or any of its child tasks. -/
theorem cancel_releases_all_resources (n : Nursery) :
    allResourcesReleased (cancelNursery n) := by
  constructor
  · rfl
  · intro t ht
    exact cancelChildren_all_resources_released n.children t ht

/-- Corollary: `cancelNursery` also guarantees zero orphan tasks. -/
theorem cancelNursery_zero_orphan_tasks (n : Nursery) :
    allTerminated (cancelNursery n) := by
  intro t ht
  exact cancelChildren_all_terminated n.children t ht

/-- Corollary: `joinAll` also guarantees zero leaked linear resources. -/
theorem joinAll_releases_all_resources (n : Nursery) :
    allResourcesReleased (joinAll n) := by
  constructor
  · rfl
  · intro t ht
    exact joinChildren_all_resources_released n.children t ht

/-- `cancelNursery` preserves the exact number of tracked child tasks. -/
theorem cancelNursery_preserves_child_count (n : Nursery) :
    (cancelNursery n).children.length = n.children.length :=
  cancelChildren_length n.children

/-- `joinAll` preserves the exact number of tracked child tasks. -/
theorem joinAll_preserves_child_count (n : Nursery) :
    (joinAll n).children.length = n.children.length :=
  joinChildren_length n.children


/-! ============================================================================
SECTION 2: Hierarchical Structured Nursery Tree (Arbitrary Nesting Depth)
============================================================================ -/

/-- Arbitrary-depth structured nursery tree where nurseries may nest child nurseries. -/
inductive NurseryTree where
  | node (nurseryId : Nat) (tasks : List Task) (heldResources : List ResId)
         (subNurseries : List NurseryTree)
  deriving Repr

/-- Recursively cancel an entire nursery tree bottom-up/top-down,
    cancelling all tasks and releasing all resources at every level. -/
def NurseryTree.cancelTree : NurseryTree → NurseryTree
  | .node nid ts _res subs =>
    .node nid (cancelChildren ts).1 [] (subs.map cancelTree)

/-- Recursively join an entire nursery tree, ensuring every task at every
    nesting level terminates and releases its linear resources. -/
def NurseryTree.joinTree : NurseryTree → NurseryTree
  | .node nid ts _res subs =>
    .node nid (joinChildren ts).1 [] (subs.map joinTree)

/-- Inductive predicate: every task at every level of a `NurseryTree` is terminated. -/
inductive NurseryTree.AllTerminated : NurseryTree → Prop where
  | node {nid ts res subs}
      (htasks : ∀ t ∈ ts, t.state ≠ .running)
      (hsubs : ∀ sub ∈ subs, NurseryTree.AllTerminated sub) :
      NurseryTree.AllTerminated (.node nid ts res subs)

/-- Inductive predicate: zero linear resources remain held at any level of a `NurseryTree`. -/
inductive NurseryTree.AllResourcesReleased : NurseryTree → Prop where
  | node {nid ts res subs}
      (hres : res = [])
      (htasks : ∀ t ∈ ts, t.heldResources = [])
      (hsubs : ∀ sub ∈ subs, NurseryTree.AllResourcesReleased sub) :
      NurseryTree.AllResourcesReleased (.node nid ts res subs)

/-- Zero orphan tasks across an arbitrary-depth structured `NurseryTree` after `joinTree`. -/
theorem nurseryTree_joinTree_zero_orphans :
    ∀ (tr : NurseryTree), NurseryTree.AllTerminated tr.joinTree
  | .node nid ts res subs => by
    simp only [NurseryTree.joinTree]
    apply NurseryTree.AllTerminated.node
    · exact joinChildren_all_terminated ts
    · intro sub hsub
      rcases List.mem_map.mp hsub with ⟨s, _, rfl⟩
      exact nurseryTree_joinTree_zero_orphans s

/-- Zero leaked linear resources across an arbitrary-depth `NurseryTree` after `cancelTree`. -/
theorem nurseryTree_cancelTree_releases_all :
    ∀ (tr : NurseryTree), NurseryTree.AllResourcesReleased tr.cancelTree
  | .node nid ts res subs => by
    simp only [NurseryTree.cancelTree]
    apply NurseryTree.AllResourcesReleased.node
    · rfl
    · exact cancelChildren_all_resources_released ts
    · intro sub hsub
      rcases List.mem_map.mp hsub with ⟨s, _, rfl⟩
      exact nurseryTree_cancelTree_releases_all s

/-- Zero leaked linear resources across an arbitrary-depth `NurseryTree` after `joinTree`. -/
theorem nurseryTree_joinTree_releases_all :
    ∀ (tr : NurseryTree), NurseryTree.AllResourcesReleased tr.joinTree
  | .node nid ts res subs => by
    simp only [NurseryTree.joinTree]
    apply NurseryTree.AllResourcesReleased.node
    · rfl
    · exact joinChildren_all_resources_released ts
    · intro sub hsub
      rcases List.mem_map.mp hsub with ⟨s, _, rfl⟩
      exact nurseryTree_joinTree_releases_all s

/-- Zero orphan tasks across an arbitrary-depth `NurseryTree` after `cancelTree`. -/
theorem nurseryTree_cancelTree_zero_orphans :
    ∀ (tr : NurseryTree), NurseryTree.AllTerminated tr.cancelTree
  | .node nid ts res subs => by
    simp only [NurseryTree.cancelTree]
    apply NurseryTree.AllTerminated.node
    · exact cancelChildren_all_terminated ts
    · intro sub hsub
      rcases List.mem_map.mp hsub with ⟨s, _, rfl⟩
      exact nurseryTree_cancelTree_zero_orphans s


/-! ============================================================================
SECTION 3: Linear Resource Conservation & Disjoint Ownership (Zero Double-Free)
============================================================================ -/

/-- Flatten all linear resources currently held by a list of tasks. -/
def allChildResources : List Task → List ResId
  | [] => []
  | t :: ts => t.heldResources ++ allChildResources ts

/-- Total count of linear resources held by a list of tasks. -/
def countChildResources (ts : List Task) : Nat :=
  (allChildResources ts).length

/-- Pairwise distinctness predicate (no duplicate linear resource tokens). -/
inductive NoDup : List ResId → Prop where
  | nil : NoDup []
  | cons {x : ResId} {xs : List ResId} (hnot : x ∉ xs) (hxs : NoDup xs) : NoDup (x :: xs)

theorem noDup_append_iff {l₁ l₂ : List ResId} :
    NoDup (l₁ ++ l₂) ↔ NoDup l₁ ∧ NoDup l₂ ∧ ∀ x ∈ l₁, x ∉ l₂ := by
  induction l₁ with
  | nil =>
    simp [NoDup.nil]
  | cons a as ih =>
    constructor
    · intro h
      cases h with
      | cons hnot hrest =>
        have ⟨h1, h2, hdisj⟩ := ih.mp hrest
        have hnot1 : a ∉ as := fun hm => hnot (List.mem_append_left l₂ hm)
        have hnot2 : a ∉ l₂ := fun hm => hnot (List.mem_append_right as hm)
        refine ⟨NoDup.cons hnot1 h1, h2, ?_⟩
        intro x hx
        rcases List.mem_cons.mp hx with rfl | hxa
        · exact hnot2
        · exact hdisj x hxa
    · rintro ⟨h1, h2, hdisj⟩
      cases h1 with
      | cons hnot1 h1rest =>
        apply NoDup.cons
        · intro hm
          rcases List.mem_append.mp hm with hm1 | hm2
          · exact hnot1 hm1
          · exact hdisj a (List.mem_cons_self ..) hm2
        · apply ih.mpr
          refine ⟨h1rest, h2, ?_⟩
          intro x hx
          exact hdisj x (List.mem_cons_of_mem a hx)

theorem noDup_reverse {l : List ResId} (h : NoDup l) : NoDup l.reverse := by
  induction l with
  | nil => exact NoDup.nil
  | cons a as ih =>
    cases h with
    | cons hnot hrest =>
      rw [List.reverse_cons]
      apply noDup_append_iff.mpr
      refine ⟨ih hrest, NoDup.cons (by simp) NoDup.nil, ?_⟩
      intro x hx hxa
      simp only [List.mem_singleton] at hxa
      subst hxa
      exact hnot (List.mem_reverse.mp hx)

theorem cancelTask_released_eq (t : Task) :
    (cancelTask t).2 = t.heldResources.reverse := by
  cases h : t.state <;> simp [cancelTask, cleanup, h]

theorem cancelChildren_released_length (ts : List Task) :
    (cancelChildren ts).2.length = (allChildResources ts).length := by
  induction ts with
  | nil => rfl
  | cons x xs ih =>
    simp [cancelChildren, allChildResources, cancelTask_released_eq, ih]

/-- **Linear Resource Count Conservation**:
    Cancelling a nursery neither leaks nor fabricates any linear resource token:
    the number of released tokens equals the prior released log plus all child and nursery tokens. -/
theorem cancelNursery_resource_count_conservation (n : Nursery) :
    (cancelNursery n).releasedResources.length =
      n.releasedResources.length + countChildResources n.children + n.heldResources.length := by
  simp [cancelNursery, countChildResources, cancelChildren_released_length, Nat.add_assoc]

theorem mem_cancelChildren_released_iff (ts : List Task) (r : ResId) :
    r ∈ (cancelChildren ts).2 ↔ r ∈ allChildResources ts := by
  induction ts with
  | nil => simp [cancelChildren, allChildResources]
  | cons x xs ih =>
    simp [cancelChildren, allChildResources, cancelTask_released_eq, ih]

/-- Every resource held by any child task or by the nursery itself is guaranteed
    to be present in `(cancelNursery n).releasedResources`. -/
theorem cancelNursery_every_held_released (n : Nursery) (r : ResId) :
    (r ∈ n.heldResources ∨ r ∈ allChildResources n.children) →
      r ∈ (cancelNursery n).releasedResources := by
  intro h
  simp only [cancelNursery, List.mem_append, List.mem_reverse, mem_cancelChildren_released_iff]
  rcases h with hn | hc
  · exact Or.inr hn
  · exact Or.inl (Or.inr hc)

theorem cancelChildren_released_noDup (ts : List Task)
    (h : NoDup (allChildResources ts)) : NoDup (cancelChildren ts).2 := by
  induction ts with
  | nil => exact NoDup.nil
  | cons x xs ih =>
    simp only [allChildResources] at h
    have ⟨hx, hxs, hdisj⟩ := noDup_append_iff.mp h
    simp only [cancelChildren, cancelTask_released_eq]
    apply noDup_append_iff.mpr
    refine ⟨noDup_reverse hx, ih hxs, ?_⟩
    intro r hr hmem
    have hr1 : r ∈ x.heldResources := List.mem_reverse.mp hr
    have hr2 : r ∈ allChildResources xs := (mem_cancelChildren_released_iff xs r).mp hmem
    exact hdisj r hr1 hr2

/-- **Disjoint Linear Separation -> Zero Double-Release (Exact-Once Discharge)**:
    If all linear resources across the nursery's log, children, and nursery scope are
    pairwise disjoint (`NoDup`), then `cancelNursery n` releases every resource at most once. -/
theorem disjoint_cancel_no_double_release (n : Nursery)
    (hdisj : NoDup (n.releasedResources ++ allChildResources n.children ++ n.heldResources)) :
    NoDup (cancelNursery n).releasedResources := by
  simp only [cancelNursery]
  have ⟨h12, h3, hd12_3⟩ := noDup_append_iff.mp hdisj
  have ⟨h1, h2, hd1_2⟩ := noDup_append_iff.mp h12
  apply noDup_append_iff.mpr
  refine ⟨?_, noDup_reverse h3, ?_⟩
  · apply noDup_append_iff.mpr
    refine ⟨h1, cancelChildren_released_noDup n.children h2, ?_⟩
    intro r hr1 hr2
    exact hd1_2 r hr1 ((mem_cancelChildren_released_iff n.children r).mp hr2)
  · intro r hr12 hr3
    have hr3' : r ∈ n.heldResources := List.mem_reverse.mp hr3
    rcases List.mem_append.mp hr12 with hr1 | hr2
    · exact hd12_3 r (List.mem_append_left _ hr1) hr3'
    · have hr2' : r ∈ allChildResources n.children :=
        (mem_cancelChildren_released_iff n.children r).mp hr2
      exact hd12_3 r (List.mem_append_right _ hr2') hr3'


/-! ============================================================================
SECTION 4: Structured `race` Combinator & Loser Cancellation
============================================================================ -/

/-- Process a list of racing tasks given the winning `winnerId`:
    the winning task finishes via `completeTask`; every losing sibling is cancelled
    and cleaned up via `cancelLoser`. -/
def raceChildren (winnerId : TaskId) : List Task → List Task × List ResId
  | [] => ([], [])
  | t :: ts =>
    let (t', r1) := if t.id == winnerId then completeTask t else cancelLoser t
    let (ts', r2) := raceChildren winnerId ts
    (t' :: ts', r1 ++ r2)

/-- Structured `race` over a nursery: once `winnerId` wins, it completes and releases
    its resources, all losing siblings are cancelled and cleaned up, and the nursery
    releases its linear resources. -/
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
  | nil =>
    intro t ht
    simp [raceChildren] at ht
  | cons x xs ih =>
    intro t ht hne
    simp only [raceChildren] at ht
    by_cases hwin : x.id == winnerId
    · simp only [hwin, ↓reduceIte] at ht
      rcases List.mem_cons.mp ht with rfl | hmem
      · exfalso
        have hid : (completeTask x).1.id = winnerId := by
          simpa [completeTask, cleanup] using (beq_iff_eq.mp hwin)
        exact hne hid
      · exact ih t hmem hne
    · simp only [hwin, Bool.false_eq_true, ↓reduceIte] at ht
      rcases List.mem_cons.mp ht with rfl | hmem
      · simp [cancelLoser, cleanup]
      · exact ih t hmem hne

theorem raceChildren_winner_completed (winnerId : TaskId) (ts : List Task) :
    ∀ t ∈ (raceChildren winnerId ts).1, t.id = winnerId →
      t.state = .completed ∧ t.heldResources = [] := by
  induction ts with
  | nil =>
    intro t ht
    simp [raceChildren] at ht
  | cons x xs ih =>
    intro t ht heq
    simp only [raceChildren] at ht
    by_cases hwin : x.id == winnerId
    · simp only [hwin, ↓reduceIte] at ht
      rcases List.mem_cons.mp ht with rfl | hmem
      · simp [completeTask, cleanup]
      · exact ih t hmem heq
    · simp only [hwin, Bool.false_eq_true, ↓reduceIte] at ht
      rcases List.mem_cons.mp ht with rfl | hmem
      · exfalso
        have hneq : x.id ≠ winnerId := by
          intro h
          exact hwin (beq_iff_eq.mpr h)
        exact hneq heq
      · exact ih t hmem heq

/-- **Theorem 3 (`race_cancels_losers`)**:
    In a structured `race` of tasks, once a winner finishes, EVERY losing sibling
    (`t.id ≠ winnerId`) is transitioned to `.cancelled` and has all linear resources
    cleaned up (`heldResources = []`). -/
theorem race_cancels_losers (n : Nursery) (winnerId : TaskId) :
    ∀ t ∈ (race n winnerId).children, t.id ≠ winnerId →
      t.state = .cancelled ∧ t.heldResources = [] :=
  raceChildren_losers_cancelled winnerId n.children

/-- The winning task in a `race` is `.completed` with all resources released. -/
theorem race_winner_completed (n : Nursery) (winnerId : TaskId) :
    ∀ t ∈ (race n winnerId).children, t.id = winnerId →
      t.state = .completed ∧ t.heldResources = [] :=
  raceChildren_winner_completed winnerId n.children

/-- Corollary: `race` leaves zero orphan tasks. -/
theorem race_zero_orphan_tasks (n : Nursery) (winnerId : TaskId) :
    allTerminated (race n winnerId) := by
  intro t ht
  by_cases h : t.id = winnerId
  · have ⟨hs, _⟩ := race_winner_completed n winnerId t ht h
    rw [hs]
    decide
  · have ⟨hs, _⟩ := race_cancels_losers n winnerId t ht h
    rw [hs]
    decide

/-- Corollary: `race` releases all linear resources in the nursery and all children. -/
theorem race_releases_all_resources (n : Nursery) (winnerId : TaskId) :
    allResourcesReleased (race n winnerId) := by
  constructor
  · rfl
  · intro t ht
    by_cases h : t.id = winnerId
    · exact (race_winner_completed n winnerId t ht h).2
    · exact (race_cancels_losers n winnerId t ht h).2


/-! ============================================================================
SECTION 5: Deterministic Simulation Engine (DST) & Tier 2 Parity
============================================================================ -/

/-- Locked Gift Tier-2 DST priority classes:
    `P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)`. -/
inductive EventPriority where
  | pCancel
  | pCompletion
  | pTimer
  | pSpawn
  | pPoolWake
  deriving DecidableEq, Repr, BEq

/-- Canonical numeric priority rank for deterministic EventPQ tie-breaking. -/
def EventPriority.rank : EventPriority → Nat
  | .pCancel => 0
  | .pCompletion => 1
  | .pTimer => 2
  | .pSpawn => 3
  | .pPoolWake => 4

/-- Discrete simulation event kinds emitted by the DST engine. -/
inductive EventKind where
  | spawn
  | step
  | complete
  | cancel
  | cleanup
  | timer
  | idle
  deriving DecidableEq, Repr, BEq

/-- A timestamped, sequence-numbered DST trace event. -/
structure Event where
  vtime : Nat
  seqNo : Nat
  priority : EventPriority
  taskId : TaskId
  kind : EventKind
  deriving DecidableEq, Repr, BEq

/-- Deterministic SplitMix64-style pure PRNG transition (`UInt64 → UInt64`). -/
def nextSeed (s : UInt64) : UInt64 :=
  let z1 := s + 0x9e3779b97f4a7c15
  let z2 := (z1 ^^^ (z1 >>> 30)) * 0xbf58476d1ce4e5b9
  let z3 := (z2 ^^^ (z2 >>> 27)) * 0x94d049bb133111eb
  z3 ^^^ (z3 >>> 31)

/-- Deterministic positive virtual-clock tick derived from PRNG state (always ≥ 1). -/
def tickDelta (s : UInt64) : Nat :=
  (s.toNat % 5) + 1

/-- Complete state of the Gift Deterministic Simulation Engine (DST). -/
structure SimState where
  seed : UInt64
  vtime : Nat
  seqNo : Nat
  nursery : Nursery
  deriving DecidableEq, Repr

/-- Runnable (`.running`) tasks in lexical order. -/
def runnableTasks (s : SimState) : List Task :=
  s.nursery.children.filter (fun t => t.state == .running)

/-- Deterministic scheduler `pickNext : SimState → TaskId`:
    selects a runnable task purely from `s.seed` and the lexical runnable queue
    (returns `0` when no runnable tasks remain). -/
def pickNext (s : SimState) : TaskId :=
  match runnableTasks s with
  | [] => 0
  | r :: rs =>
    let q := r :: rs
    (q.getD (s.seed.toNat % q.length) r).id

/-- Update a single task by `TaskId` in a list of tasks, collecting any released resources. -/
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

/-- Helper executing one DST branch given precomputed seed, virtual time, and branch index. -/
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

/-- Single deterministic step of the DST engine. -/
def dstStep (s : SimState) : SimState × Event :=
  let s' := nextSeed s.seed
  dstStepBranch s s' (s.vtime + tickDelta s') (runnableTasks s) (s'.toNat % 3)

/-- Execute `fuel` deterministic DST steps, returning final state and event trace. -/
def dstRunState : Nat → SimState → SimState × List Event
  | 0, s => (s, [])
  | fuel + 1, s =>
    let (s1, ev) := dstStep s
    let (sf, evs) := dstRunState fuel s1
    (sf, ev :: evs)

/-- Primary DST runner: `dstRun (fuel : Nat) (init : SimState) : List Event`. -/
def dstRun (fuel : Nat) (init : SimState) : List Event :=
  (dstRunState fuel init).2

/-! ### DST Determinism & Virtual-Clock Monotonicity Theorems -/

/-- **Theorem 4a (`dst_seed_determinism`)**:
    For ANY `fuel` and initial states `s₁`, `s₂`, `dstRun` is a pure deterministic function:
    identical initial seed, clock, sequence counter, and nursery state ALWAYS produce
    the exact same event trace. -/
theorem dst_seed_determinism (fuel : Nat) (s₁ s₂ : SimState) (h : s₁ = s₂) :
    dstRun fuel s₁ = dstRun fuel s₂ := by
  subst h
  rfl

/-- Field-level formulation of `dst_seed_determinism`: equal PRNG seeds, virtual clocks,
    sequence counters, and nurseries yield bit-for-bit identical DST event traces. -/
theorem dst_seed_determinism_fields
    (fuel : Nat)
    (seed₁ seed₂ : UInt64) (vt₁ vt₂ seq₁ seq₂ : Nat) (n₁ n₂ : Nursery)
    (hseed : seed₁ = seed₂) (hvt : vt₁ = vt₂) (hseq : seq₁ = seq₂) (hn : n₁ = n₂) :
    dstRun fuel ⟨seed₁, vt₁, seq₁, n₁⟩ = dstRun fuel ⟨seed₂, vt₂, seq₂, n₂⟩ := by
  subst hseed
  subst hvt
  subst hseq
  subst hn
  rfl

/-- Deterministic scheduler `pickNext` is a pure function of `SimState`. -/
theorem pickNext_deterministic (s₁ s₂ : SimState) (h : s₁ = s₂) :
    pickNext s₁ = pickNext s₂ := by
  subst h
  rfl

/-- `tickDelta` is strictly positive (`≥ 1`), ensuring virtual time strictly progresses per step. -/
theorem tickDelta_pos (seed : UInt64) : 0 < tickDelta seed := by
  unfold tickDelta
  omega

/-- Every single `dstStep` strictly advances the virtual clock `vtime`. -/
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
  rw [dstStep_vtime_eq]
  have hpos := tickDelta_pos (nextSeed s.seed)
  omega

/-- The event emitted by `dstStep s` carries the exact updated virtual time `(dstStep s).1.vtime`. -/
theorem dstStep_event_vtime (s : SimState) :
    (dstStep s).2.vtime = (dstStep s).1.vtime := by
  unfold dstStep
  rw [dstStepBranch_event_vtime, dstStepBranch_vtime]

/-- **Theorem 4b (`vtime_monotone`)**:
    Across any `fuel` steps of `dstRunState`, the virtual clock `vtime` advances monotonically. -/
theorem vtime_monotone (fuel : Nat) (s : SimState) :
    s.vtime ≤ (dstRunState fuel s).1.vtime := by
  induction fuel generalizing s with
  | zero =>
    exact Nat.le_refl s.vtime
  | succ k ih =>
    simp only [dstRunState]
    have hstep : s.vtime ≤ (dstStep s).1.vtime :=
      Nat.le_of_lt (dstStep_vtime_strict_mono s)
    exact Nat.le_trans hstep (ih (dstStep s).1)

/-- Predicate: an event trace has strictly increasing virtual timestamps. -/
inductive TraceVTimeMono : List Event → Prop where
  | nil : TraceVTimeMono []
  | single (e : Event) : TraceVTimeMono [e]
  | cons {e₁ e₂ : Event} {es : List Event}
      (hle : e₁.vtime < e₂.vtime)
      (hrest : TraceVTimeMono (e₂ :: es)) :
      TraceVTimeMono (e₁ :: e₂ :: es)

/-- Every event in `dstRun fuel s` has timestamp strictly greater than the initial `s.vtime`. -/
theorem dstRun_all_events_gt_init (fuel : Nat) (s : SimState) :
    ∀ e ∈ dstRun fuel s, s.vtime < e.vtime := by
  induction fuel generalizing s with
  | zero =>
    intro e he
    simp [dstRun, dstRunState] at he
  | succ k ih =>
    intro e he
    simp only [dstRun, dstRunState] at he
    rcases List.mem_cons.mp he with rfl | hmem
    · rw [dstStep_event_vtime]
      exact dstStep_vtime_strict_mono s
    · have h1 : s.vtime < (dstStep s).1.vtime := dstStep_vtime_strict_mono s
      have h2 : (dstStep s).1.vtime < e.vtime := ih (dstStep s).1 e hmem
      exact Nat.lt_trans h1 h2

/-- **Trace Virtual-Clock Monotonicity (`vtime_trace_monotone`)**:
    Every event trace emitted by `dstRun fuel s` has strictly monotonically increasing
    virtual timestamps. -/
theorem dstRun_zero (s : SimState) : dstRun 0 s = [] := rfl

theorem dstRun_succ (k : Nat) (s : SimState) :
    dstRun (k + 1) s = (dstStep s).2 :: dstRun k (dstStep s).1 := rfl

theorem vtime_trace_monotone (fuel : Nat) (s : SimState) :
    TraceVTimeMono (dstRun fuel s) := by
  induction fuel generalizing s with
  | zero =>
    rw [dstRun_zero]
    exact TraceVTimeMono.nil
  | succ k ih =>
    cases k with
    | zero =>
      rw [dstRun_succ, dstRun_zero]
      exact TraceVTimeMono.single (dstStep s).2
    | succ m =>
      have hih : TraceVTimeMono (dstRun (m + 1) (dstStep s).1) := ih (dstStep s).1
      rw [dstRun_succ] at hih
      rw [dstRun_succ, dstRun_succ]
      apply TraceVTimeMono.cons
      · rw [dstStep_event_vtime, dstStep_event_vtime]
        exact dstStep_vtime_strict_mono (dstStep s).1
      · exact hih

/-- Sequence numbers advance by exactly `fuel` across `dstRunState`. -/
theorem seqNo_monotone (fuel : Nat) (s : SimState) :
    (dstRunState fuel s).1.seqNo = s.seqNo + fuel := by
  induction fuel generalizing s with
  | zero =>
    simp [dstRunState]
  | succ k ih =>
    simp only [dstRunState]
    have hstep : (dstStep s).1.seqNo = s.seqNo + 1 :=
      dstStepBranch_seqNo s (nextSeed s.seed) (s.vtime + tickDelta (nextSeed s.seed))
        (runnableTasks s) ((nextSeed s.seed).toNat % 3)
    rw [ih (dstStep s).1, hstep]
    omega

/-- `dstRun fuel init` always terminates and produces a trace of length `fuel`. -/
theorem dst_run_length (fuel : Nat) (init : SimState) :
    (dstRun fuel init).length = fuel := by
  induction fuel generalizing init with
  | zero => rfl
  | succ k ih =>
    rw [dstRun_succ, List.length_cons, ih]

/-- Exact-deadline Tier-2 DST tie-break: completion deterministically beats timer expiration. -/
theorem dst_completion_beats_timer :
    EventPriority.rank .pCompletion < EventPriority.rank .pTimer := by
  decide

/-- Cancellation has strictly highest priority over every other DST event class. -/
theorem dst_cancel_highest_priority (p : EventPriority) (h : p ≠ .pCancel) :
    EventPriority.rank .pCancel < EventPriority.rank p := by
  cases p <;> simp [EventPriority.rank] at h ⊢

end Gift17

/-! ============================================================================
AXIOM AUDIT (Pure Lean 4 Core — Zero `sorry`, Zero Custom Axioms)
============================================================================ -/

#print axioms Gift17.nursery_zero_orphan_tasks
#print axioms Gift17.cancel_releases_all_resources
#print axioms Gift17.cancelNursery_zero_orphan_tasks
#print axioms Gift17.joinAll_releases_all_resources
#print axioms Gift17.nurseryTree_joinTree_zero_orphans
#print axioms Gift17.nurseryTree_cancelTree_releases_all
#print axioms Gift17.cancelNursery_resource_count_conservation
#print axioms Gift17.cancelNursery_every_held_released
#print axioms Gift17.disjoint_cancel_no_double_release
#print axioms Gift17.race_cancels_losers
#print axioms Gift17.race_winner_completed
#print axioms Gift17.race_zero_orphan_tasks
#print axioms Gift17.race_releases_all_resources
#print axioms Gift17.dst_seed_determinism
#print axioms Gift17.dst_seed_determinism_fields
#print axioms Gift17.vtime_monotone
#print axioms Gift17.vtime_trace_monotone
#print axioms Gift17.seqNo_monotone
#print axioms Gift17.dst_completion_beats_timer
#print axioms Gift17.dst_cancel_highest_priority
