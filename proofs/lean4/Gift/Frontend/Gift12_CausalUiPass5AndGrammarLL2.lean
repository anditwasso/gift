-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M6)
-- @spec(SPEC-M2) @spec(SPEC-M5) @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-
  Gift12_CausalUiPass5AndGrammarLL2.lean
  ======================================
  Self-contained Lean 4.36.0 (pure core, zero Mathlib) formalization of:
    1. Pass-5 Causal UI Glitch-Freedom & Single-Pass Optimality (Gift Doc 77)
    2. Arena<T>/Key<T> Slot-Stamp ABA-Freedom (Gift Doc 81)
    3. LL(2) Prefix-Disjoint Deterministic Dispatch (Gift Doc 88)

  Zero `sorry`, zero custom `axiom`, zero `admit`.
-/

namespace Gift12

/-! ============================================================================
    PART 1: Pass-5 Causal UI Glitch-Freedom & Single-Pass Optimality (Doc 77)
    ============================================================================ -/

namespace CausalUI

abbrev NodeId := Nat
abbrev State := NodeId → Int

/-- A reactive DAG where every dependency edge strictly increases topological rank,
    and each derived node's evaluation function depends only on its declared `deps`. -/
structure ReactiveDAG where
  deps     : NodeId → List NodeId
  rank     : NodeId → Nat
  fn       : NodeId → State → Int
  acyclic  : ∀ v u, u ∈ deps v → rank u < rank v
  fn_local : ∀ v st₁ st₂, (∀ u, u ∈ deps v → st₁ u = st₂ u) → fn v st₁ = fn v st₂

/-- Pointwise state update at a single node. -/
def updateState (st : State) (v : NodeId) (val : Int) : State :=
  fun x => if x = v then val else st x

theorem updateState_eq (st : State) (v : NodeId) (val : Int) :
    updateState st v val v = val := by
  simp [updateState]

theorem updateState_ne (st : State) (v x : NodeId) (val : Int) (h : x ≠ v) :
    updateState st v val x = st x := by
  simp [updateState, h]

/-- Single synchronous evaluation step for node `v`. -/
def evalStep (dag : ReactiveDAG) (st : State) (v : NodeId) : State :=
  updateState st v (dag.fn v st)

/-- Synchronous topological-order transaction evaluation over `order`. -/
def evalTopo (dag : ReactiveDAG) (sig : State) (order : List NodeId) : State :=
  order.foldl (evalStep dag) sig

theorem evalTopo_nil (dag : ReactiveDAG) (st : State) :
    evalTopo dag st [] = st := rfl

theorem evalTopo_cons (dag : ReactiveDAG) (st : State) (v : NodeId) (rest : List NodeId) :
    evalTopo dag st (v :: rest) = evalTopo dag (evalStep dag st v) rest := rfl

/-- Any node not appearing in `order` retains its pre-transaction value. -/
theorem evalTopo_preserves_unlisted (dag : ReactiveDAG) (order : List NodeId)
    (st : State) (x : NodeId) (hx : x ∉ order) :
    evalTopo dag st order x = st x := by
  induction order generalizing st with
  | nil => rfl
  | cons a rest ih =>
    have hne : x ≠ a := fun h => hx (by simp [h])
    have hrest : x ∉ rest := fun h => hx (by simp [h])
    rw [evalTopo_cons, ih (evalStep dag st a) hrest]
    exact updateState_ne st a x (dag.fn a st) hne

/-- Input signals (nodes outside the derived topological list) are preserved verbatim. -/
theorem evalTopo_input_preserved (dag : ReactiveDAG) (sig : State)
    (order : List NodeId) (x : NodeId) (hx : x ∉ order) :
    evalTopo dag sig order x = sig x :=
  evalTopo_preserves_unlisted dag order sig x hx

/-- A list of nodes is sorted in non-decreasing topological rank order. -/
def RankSorted (dag : ReactiveDAG) (order : List NodeId) : Prop :=
  List.Pairwise (fun a b => dag.rank a ≤ dag.rank b) order

/-- A list of nodes is sorted in strictly increasing topological rank order. -/
def StrictRankSorted (dag : ReactiveDAG) (order : List NodeId) : Prop :=
  List.Pairwise (fun a b => dag.rank a < dag.rank b) order

/-- Strict rank ordering implies non-decreasing rank ordering. -/
theorem strictRankSorted_imp_rankSorted (dag : ReactiveDAG) (order : List NodeId)
    (h : StrictRankSorted dag order) : RankSorted dag order := by
  induction h with
  | nil => exact List.Pairwise.nil
  | cons hhead _ ih =>
    exact List.Pairwise.cons (fun b hb => Nat.le_of_lt (hhead b hb)) ih

/-- Strict rank ordering automatically implies `Nodup`. -/
theorem strictRankSorted_nodup (dag : ReactiveDAG) (order : List NodeId)
    (h : StrictRankSorted dag order) : order.Nodup := by
  induction h with
  | nil => exact List.Pairwise.nil
  | cons hhead _ ih =>
    exact List.Pairwise.cons (fun b hb heq => by
      subst heq
      exact Nat.lt_irrefl _ (hhead _ hb)) ih

/-- **Theorem 1 (Pass-5 Causal UI Topological Consistency / Glitch-Freedom)**:
    After `evalTopo`, EVERY derived node `v ∈ order` equals `dag.fn v` applied to
    the FINAL post-transaction state `evalTopo dag sig order`. Zero transient
    inconsistent states remain. -/
theorem evalTopo_glitch_free (dag : ReactiveDAG) (sig : State) (order : List NodeId)
    (hSorted : RankSorted dag order) (hNodup : order.Nodup) :
    ∀ v, v ∈ order → evalTopo dag sig order v = dag.fn v (evalTopo dag sig order) := by
  induction order generalizing sig with
  | nil =>
    intro v hv
    cases hv
  | cons a rest ih =>
    have hSortedPair := List.pairwise_cons.mp hSorted
    have hNodupPair := List.pairwise_cons.mp hNodup
    have ha_le : ∀ b, b ∈ rest → dag.rank a ≤ dag.rank b := hSortedPair.1
    have hSortedRest : RankSorted dag rest := hSortedPair.2
    have ha_notin : a ∉ rest := fun hmem => hNodupPair.1 a hmem rfl
    have hNodupRest : rest.Nodup := hNodupPair.2
    intro v hv
    rw [evalTopo_cons]
    rcases List.mem_cons.mp hv with hveq | hvrest
    · rw [hveq]
      -- `a` is not in `rest`, so its final value is `dag.fn a sig`.
      have hFinalA : evalTopo dag (evalStep dag sig a) rest a = dag.fn a sig := by
        rw [evalTopo_preserves_unlisted dag rest (evalStep dag sig a) a ha_notin]
        exact updateState_eq sig a (dag.fn a sig)
      rw [hFinalA]
      -- Every dependency `u` of `a` has `rank u < rank a`, so `u ≠ a` and `u ∉ rest`.
      apply dag.fn_local a sig (evalTopo dag (evalStep dag sig a) rest)
      intro u hu
      have hlt : dag.rank u < dag.rank a := dag.acyclic a u hu
      have hu_ne_a : u ≠ a := fun heq => by
        subst heq
        exact Nat.lt_irrefl _ hlt
      have hu_notin_rest : u ∉ rest := fun hmem => by
        have hle := ha_le u hmem
        exact Nat.not_lt_of_ge hle hlt
      rw [evalTopo_preserves_unlisted dag rest (evalStep dag sig a) u hu_notin_rest]
      exact (updateState_ne sig a u (dag.fn a sig) hu_ne_a).symm
    · exact ih (evalStep dag sig a) hSortedRest hNodupRest v hvrest

/-- A state `st` is glitch-free with respect to `dag`, input signals `sig`, and
    derived node set `order` if it preserves all inputs and satisfies every
    derived node equation simultaneously. -/
def IsGlitchFree (dag : ReactiveDAG) (sig : State) (order : List NodeId) (st : State) : Prop :=
  (∀ x, x ∉ order → st x = sig x) ∧
  (∀ v, v ∈ order → st v = dag.fn v st)

/-- `evalTopo` produces a globally glitch-free post-transaction state. -/
theorem evalTopo_is_glitch_free (dag : ReactiveDAG) (sig : State) (order : List NodeId)
    (hSorted : RankSorted dag order) (hNodup : order.Nodup) :
    IsGlitchFree dag sig order (evalTopo dag sig order) :=
  ⟨evalTopo_input_preserved dag sig order, evalTopo_glitch_free dag sig order hSorted hNodup⟩

/-- Auxiliary strong induction lemma: any two glitch-free states for the same
    `dag`, `sig`, and `order` agree on all nodes of rank `< n`. -/
private theorem glitch_free_unique_lt (dag : ReactiveDAG) (sig : State) (order : List NodeId)
    (st₁ st₂ : State)
    (h₁ : IsGlitchFree dag sig order st₁) (h₂ : IsGlitchFree dag sig order st₂) :
    ∀ n x, dag.rank x < n → st₁ x = st₂ x := by
  intro n
  induction n with
  | zero =>
    intro x hx
    exact absurd hx (Nat.not_lt_zero _)
  | succ k ih =>
    intro x hx
    by_cases hmem : x ∈ order
    · rw [h₁.2 x hmem, h₂.2 x hmem]
      apply dag.fn_local x st₁ st₂
      intro u hu
      have hlt : dag.rank u < dag.rank x := dag.acyclic x u hu
      exact ih u (Nat.lt_of_lt_of_le hlt (Nat.le_of_lt_succ hx))
    · rw [h₁.1 x hmem, h₂.1 x hmem]

/-- **Theorem 2 (Unique Denotational Fixpoint)**:
    There is at most ONE glitch-free post-transaction state for a given reactive DAG,
    input signal assignment, and derived node set. -/
theorem glitch_free_unique (dag : ReactiveDAG) (sig : State) (order : List NodeId)
    (st₁ st₂ : State)
    (h₁ : IsGlitchFree dag sig order st₁) (h₂ : IsGlitchFree dag sig order st₂) :
    ∀ x, st₁ x = st₂ x := by
  intro x
  exact glitch_free_unique_lt dag sig order st₁ st₂ h₁ h₂ (dag.rank x + 1) x (Nat.lt_succ_self _)

/-- **Corollary (Topological Order Independence)**:
    Any two valid topological orderings of the same set of derived nodes compute
    the exact same post-transaction state. -/
theorem evalTopo_order_independent (dag : ReactiveDAG) (sig : State)
    (order₁ order₂ : List NodeId)
    (hS₁ : RankSorted dag order₁) (hN₁ : order₁.Nodup)
    (hS₂ : RankSorted dag order₂) (hN₂ : order₂.Nodup)
    (hSame : ∀ x, x ∈ order₁ ↔ x ∈ order₂) :
    ∀ x, evalTopo dag sig order₁ x = evalTopo dag sig order₂ x := by
  have h₁ := evalTopo_is_glitch_free dag sig order₁ hS₁ hN₁
  have h₂_raw := evalTopo_is_glitch_free dag sig order₂ hS₂ hN₂
  have h₂ : IsGlitchFree dag sig order₁ (evalTopo dag sig order₂) := by
    constructor
    · intro x hx
      exact h₂_raw.1 x (fun h => hx ((hSame x).mpr h))
    · intro v hv
      exact h₂_raw.2 v ((hSame v).mp hv)
  exact glitch_free_unique dag sig order₁ _ _ h₁ h₂

/-- Number of times node `v` is evaluated during a synchronous `evalTopo` pass. -/
def evalCount (order : List NodeId) (v : NodeId) : Nat :=
  order.count v

/-- Instrumented evaluation returning both final state and the exact evaluation trace
    (the list of nodes evaluated in order). -/
def evalTopoWithTrace (dag : ReactiveDAG) (sig : State) (order : List NodeId) :
    State × List NodeId :=
  (evalTopo dag sig order, order)

theorem evalCount_eq_zero_of_not_mem (order : List NodeId) (v : NodeId) (h : v ∉ order) :
    evalCount order v = 0 := by
  unfold evalCount
  exact List.count_eq_zero.mpr h

/-- **Theorem 3a (Single-Pass Optimality)**:
    When `order.Nodup` holds, every node `v` is evaluated AT MOST ONCE per transaction. -/
theorem single_pass_optimality (order : List NodeId) (hNodup : order.Nodup) (v : NodeId) :
    evalCount order v ≤ 1 := by
  unfold evalCount
  induction order with
  | nil => simp
  | cons a rest ih =>
    have hPair := List.pairwise_cons.mp hNodup
    have ha_notin : a ∉ rest := fun h => hPair.1 a h rfl
    have ihRest := ih hPair.2
    simp only [List.count_cons]
    by_cases hEq : a == v
    · have hv : a = v := eq_of_beq hEq
      subst hv
      have hzero : rest.count a = 0 := List.count_eq_zero.mpr ha_notin
      simp [hzero]
    · simp [hEq, ihRest]

/-- **Theorem 3b (Exact Once for Derived Nodes)**:
    Every derived node `v ∈ order` is evaluated EXACTLY ONCE per transaction. -/
theorem single_pass_exact_once (order : List NodeId) (hNodup : order.Nodup)
    (v : NodeId) (hv : v ∈ order) :
    evalCount order v = 1 := by
  have hle := single_pass_optimality order hNodup v
  have hpos : 0 < evalCount order v := List.count_pos_iff.mpr hv
  exact Nat.le_antisymm hle hpos

/-- **Theorem 3c (Exact Linear Work Bound)**:
    The total number of node evaluations in `evalTopoWithTrace` equals `order.length`. -/
theorem evalTopo_exact_work (dag : ReactiveDAG) (sig : State) (order : List NodeId) :
    (evalTopoWithTrace dag sig order).2.length = order.length := rfl

end CausalUI


/-! ============================================================================
    PART 2: Arena<T>/Key<T> Slot-Stamp ABA-Freedom (Doc 81)
    ============================================================================ -/

namespace ArenaABA

/-- A generational arena slot storing a monotonic generation stamp and optional payload. -/
structure Slot (α : Type) where
  gen : Nat
  val : Option α
  deriving Repr, DecidableEq

/-- A generational handle indexing into an `Arena`. -/
structure Key where
  idx : Nat
  gen : Nat
  deriving Repr, DecidableEq

/-- Generational arena backed by a slot table. -/
abbrev Arena (α : Type) := List (Slot α)

/-- Safe generational lookup: returns `some v` iff `k.idx` is in bounds and
    the slot's current generation stamp matches `k.gen`. -/
def get {α : Type} (arena : Arena α) (k : Key) : Option α :=
  match arena[k.idx]? with
  | some s => if s.gen = k.gen then s.val else none
  | none   => none

/-- Allocate a brand-new slot at the end of the arena with generation `0`. -/
def allocFresh {α : Type} (arena : Arena α) (v : α) : Arena α × Key :=
  let idx := arena.length
  (arena ++ [{ gen := 0, val := some v }], { idx := idx, gen := 0 })

/-- Free a slot identified by `k`: if `k` is live (`s.gen = k.gen` and occupied),
    increment `gen := s.gen + 1` and clear `val := none`. Stale or double frees are no-ops. -/
def free {α : Type} (arena : Arena α) (k : Key) : Arena α :=
  match arena[k.idx]? with
  | some s =>
    if s.gen = k.gen && s.val.isSome then
      arena.set k.idx { gen := s.gen + 1, val := none }
    else
      arena
  | none => arena

/-- Reallocate a freed slot at `idx` with new value `v`: preserves the incremented
    generation stamp (which is strictly greater than any prior freed key's `gen`)
    and returns the new live `Key`. -/
def realloc {α : Type} (arena : Arena α) (idx : Nat) (v : α) : Arena α × Option Key :=
  match arena[idx]? with
  | some s =>
    if s.val.isNone then
      (arena.set idx { gen := s.gen, val := some v }, some { idx := idx, gen := s.gen })
    else
      (arena, none)
  | none => (arena, none)

/-- Arbitrary arena mutation operations. -/
inductive ArenaOp (α : Type) where
  | allocFresh (v : α)
  | realloc    (idx : Nat) (v : α)
  | free       (k : Key)

/-- Apply a single arena operation. -/
def applyOp {α : Type} (arena : Arena α) : ArenaOp α → Arena α
  | .allocFresh v   => (allocFresh arena v).1
  | .realloc idx v  => (realloc arena idx v).1
  | .free k         => free arena k

/-- Apply an arbitrary sequence of arena operations. -/
def applyOps {α : Type} (arena : Arena α) (ops : List (ArenaOp α)) : Arena α :=
  ops.foldl applyOp arena

/-- Predicate stating that `k` currently refers to a live, occupied slot in `arena`. -/
def IsLiveKey {α : Type} (arena : Arena α) (k : Key) : Prop :=
  ∃ s, arena[k.idx]? = some s ∧ s.gen = k.gen ∧ s.val.isSome = true

/-- Predicate stating that slot `idx` exists in `arena` with generation stamp `≥ g`. -/
def SlotGenGe {α : Type} (arena : Arena α) (idx : Nat) (g : Nat) : Prop :=
  ∃ s, arena[idx]? = some s ∧ g ≤ s.gen

/-- Helper: `getElem?` on `List.set` at the same index (in-bounds). -/
private theorem getElem?_set_eq {β : Type} (l : List β) (i : Nat) (x : β) (h : i < l.length) :
    (l.set i x)[i]? = some x := by
  simp [h]

/-- Helper: `getElem?` on `List.set` at a different index. -/
private theorem getElem?_set_ne {β : Type} (l : List β) (i j : Nat) (x : β) (hne : i ≠ j) :
    (l.set i x)[j]? = l[j]? := by
  simp [List.getElem?_set_ne hne]

/-- Freshly allocated keys immediately resolve to their stored value. -/
theorem get_allocFresh {α : Type} (arena : Arena α) (v : α) :
    get (allocFresh arena v).1 (allocFresh arena v).2 = some v := by
  unfold allocFresh get
  simp

/-- Freeing a live key advances its slot's generation stamp to `k.gen + 1`. -/
theorem free_live_advances_gen {α : Type} (arena : Arena α) (k : Key)
    (hlive : IsLiveKey arena k) :
    SlotGenGe (free arena k) k.idx (k.gen + 1) := by
  rcases hlive with ⟨s, hget, hgen, hsome⟩
  have hlt : k.idx < arena.length := (List.getElem?_eq_some_iff.mp hget).1
  unfold free
  rw [hget]
  simp only [hgen, hsome, decide_true, Bool.and_self, ↓reduceIte]
  refine ⟨{ gen := k.gen + 1, val := none }, ?_, Nat.le_refl _⟩
  exact getElem?_set_eq arena k.idx { gen := k.gen + 1, val := none } hlt

/-- Every single `ArenaOp` (`allocFresh`, `realloc`, `free`) monotonically preserves
    every slot's generation lower bound `SlotGenGe`. -/
theorem applyOp_preserves_gen_ge {α : Type} (arena : Arena α) (op : ArenaOp α)
    (idx g : Nat) (h : SlotGenGe arena idx g) :
    SlotGenGe (applyOp arena op) idx g := by
  rcases h with ⟨s, hget, hle⟩
  have hlt : idx < arena.length := (List.getElem?_eq_some_iff.mp hget).1
  cases op with
  | allocFresh v =>
    dsimp only [applyOp, allocFresh]
    refine ⟨s, ?_, hle⟩
    rw [List.getElem?_append_left hlt]
    exact hget
  | realloc j v =>
    dsimp only [applyOp, realloc]
    cases hj : arena[j]? with
    | none => exact ⟨s, hget, hle⟩
    | some sj =>
      dsimp only
      by_cases hnone : sj.val.isNone = true
      · simp only [hnone, ↓reduceIte]
        by_cases heq : j = idx
        · subst heq
          rw [hget] at hj
          injection hj with hs
          subst hs
          refine ⟨{ gen := s.gen, val := some v }, ?_, hle⟩
          exact getElem?_set_eq arena j { gen := s.gen, val := some v } hlt
        · refine ⟨s, ?_, hle⟩
          rw [getElem?_set_ne arena j idx _ heq]
          exact hget
      · simp only [hnone]
        exact ⟨s, hget, hle⟩
  | free k' =>
    dsimp only [applyOp, free]
    cases hk : arena[k'.idx]? with
    | none => exact ⟨s, hget, hle⟩
    | some sk =>
      dsimp only
      by_cases hcond : (decide (sk.gen = k'.gen) && sk.val.isSome) = true
      · simp only [hcond, ↓reduceIte]
        by_cases heq : k'.idx = idx
        · subst heq
          rw [hget] at hk
          injection hk with hs
          subst hs
          refine ⟨{ gen := s.gen + 1, val := none }, ?_, Nat.le_succ_of_le hle⟩
          exact getElem?_set_eq arena k'.idx { gen := s.gen + 1, val := none } hlt
        · refine ⟨s, ?_, hle⟩
          rw [getElem?_set_ne arena k'.idx idx _ heq]
          exact hget
      · simp only [hcond]
        exact ⟨s, hget, hle⟩

/-- Any arbitrary sequence of `allocFresh`, `realloc`, and `free` operations
    monotonically preserves `SlotGenGe`. -/
theorem applyOps_preserves_gen_ge {α : Type} (arena : Arena α) (ops : List (ArenaOp α))
    (idx g : Nat) (h : SlotGenGe arena idx g) :
    SlotGenGe (applyOps arena ops) idx g := by
  induction ops generalizing arena with
  | nil => exact h
  | cons op rest ih =>
    exact ih (applyOp arena op) (applyOp_preserves_gen_ge arena op idx g h)

/-- If a slot's generation is strictly greater than `k.gen`, `get` rejects `k` with `none`. -/
theorem get_none_of_gen_gt {α : Type} (arena : Arena α) (k : Key)
    (h : SlotGenGe arena k.idx (k.gen + 1)) :
    get arena k = none := by
  rcases h with ⟨s, hget, hle⟩
  unfold get
  rw [hget]
  have hne : s.gen ≠ k.gen := fun heq => by
    rw [heq] at hle
    exact Nat.not_succ_le_self k.gen hle
  simp [hne]

/-- **Theorem 4 (Zero-ABA / Stale-Key Rejection)**:
    Once a live key `k` is freed, `get arena' k = none` across ANY subsequent
    sequence `ops` of `allocFresh`, `realloc`, and `free` operations—even when
    slot `k.idx` is repeatedly reallocated and freed. -/
theorem arena_zero_aba {α : Type} (arena : Arena α) (k : Key)
    (hlive : IsLiveKey arena k) (ops : List (ArenaOp α)) :
    get (applyOps (free arena k) ops) k = none := by
  have hgen₁ : SlotGenGe (free arena k) k.idx (k.gen + 1) :=
    free_live_advances_gen arena k hlive
  have hgen₂ : SlotGenGe (applyOps (free arena k) ops) k.idx (k.gen + 1) :=
    applyOps_preserves_gen_ge (free arena k) ops k.idx (k.gen + 1) hgen₁
  exact get_none_of_gen_gt (applyOps (free arena k) ops) k hgen₂

/-- **Theorem 5 (Realloc Strict Generation Advance & Key Distinctness)**:
    Whenever a slot previously freed from `k` is later reallocated (after any
    operation sequence `ops`), the newly issued key `kNew` has strictly greater
    generation (`k.gen < kNew.gen`), is distinct from `k`, resolves to `some v`,
    while the stale key `k` still resolves to `none`. -/
theorem realloc_after_free_strict_gen {α : Type} (arena : Arena α) (k : Key)
    (hlive : IsLiveKey arena k) (ops : List (ArenaOp α)) (v : α)
    (arena' : Arena α) (kNew : Key)
    (hrealloc : realloc (applyOps (free arena k) ops) k.idx v = (arena', some kNew)) :
    k.gen < kNew.gen ∧ kNew ≠ k ∧ get arena' kNew = some v ∧ get arena' k = none := by
  have hgen₁ := free_live_advances_gen arena k hlive
  have hgen₂ := applyOps_preserves_gen_ge (free arena k) ops k.idx (k.gen + 1) hgen₁
  rcases hgen₂ with ⟨s, hget, hle⟩
  have hlt_len : k.idx < (applyOps (free arena k) ops).length :=
    (List.getElem?_eq_some_iff.mp hget).1
  unfold realloc at hrealloc
  rw [hget] at hrealloc
  dsimp only at hrealloc
  by_cases hnone : s.val.isNone = true
  · simp only [hnone, ↓reduceIte, Prod.mk.injEq, Option.some.injEq] at hrealloc
    rcases hrealloc with ⟨hArenaEq, hKeyEq⟩
    subst hArenaEq
    subst hKeyEq
    have hgt : k.gen < s.gen := hle
    have hne : ({ idx := k.idx, gen := s.gen } : Key) ≠ k := fun heq => by
      have : s.gen = k.gen := congrArg Key.gen heq
      rw [this] at hgt
      exact Nat.lt_irrefl _ hgt
    have hgetNew : get ((applyOps (free arena k) ops).set k.idx { gen := s.gen, val := some v })
        { idx := k.idx, gen := s.gen } = some v := by
      unfold get
      rw [getElem?_set_eq _ k.idx { gen := s.gen, val := some v } hlt_len]
      simp
    have hgetOld : get ((applyOps (free arena k) ops).set k.idx { gen := s.gen, val := some v })
        k = none := by
      unfold get
      rw [getElem?_set_eq _ k.idx { gen := s.gen, val := some v } hlt_len]
      have hneGen : s.gen ≠ k.gen := fun h => by
        rw [h] at hgt
        exact Nat.lt_irrefl _ hgt
      simp [hneGen]
    exact ⟨hgt, hne, hgetNew, hgetOld⟩
  · simp only [hnone, ↓reduceIte, Prod.mk.injEq, reduceCtorEq, and_false] at hrealloc

/-- **Theorem 6 (Free Non-Interference / Frame Property)**:
    Freeing key `k₁` does not disturb lookups for any key `k₂` at a different slot index. -/
theorem free_preserves_other_slot {α : Type} (arena : Arena α) (k₁ k₂ : Key)
    (hne : k₁.idx ≠ k₂.idx) :
    get (free arena k₁) k₂ = get arena k₂ := by
  unfold free
  cases hk : arena[k₁.idx]? with
  | none => rfl
  | some s =>
    dsimp only
    by_cases hcond : (decide (s.gen = k₁.gen) && s.val.isSome) = true
    · simp only [hcond, ↓reduceIte]
      unfold get
      rw [getElem?_set_ne arena k₁.idx k₂.idx _ hne]
    · simp [hcond]

end ArenaABA


/-! ============================================================================
    PART 3: LL(2) Prefix-Disjoint Deterministic Dispatch (Doc 88)
    ============================================================================ -/

namespace GrammarLL2

abbrev NonTerm := Nat
abbrev ProdId := Nat
abbrev Lookahead2 (Tok : Type) := Tok × Tok

/-- Parser action tag to explicitly model shift vs. reduce dispatch. -/
inductive ActionKind where
  | shift
  | reduce
  deriving Repr, DecidableEq

/-- A grammar production entry in the LL(2) dispatch table. -/
structure Rule (Tok : Type) where
  lhs        : NonTerm
  prodId     : ProdId
  action     : ActionKind
  lookaheads : List (Lookahead2 Tok)
  deriving Repr, DecidableEq

/-- Two rules for the same nonterminal with different production IDs have
    disjoint 2-token lookahead sets. -/
def PairwiseDisjoint {Tok : Type} (rules : List (Rule Tok)) : Prop :=
  ∀ r₁, r₁ ∈ rules → ∀ r₂, r₂ ∈ rules →
    r₁.lhs = r₂.lhs →
    (∃ la, la ∈ r₁.lookaheads ∧ la ∈ r₂.lookaheads) →
    r₁.prodId = r₂.prodId ∧ r₁.action = r₂.action

/-- Relational specification: lookahead pair `la` matches production `p` (with action `act`)
    for nonterminal `nt`. -/
def Matches {Tok : Type} (rules : List (Rule Tok)) (nt : NonTerm)
    (la : Lookahead2 Tok) (p : ProdId) (act : ActionKind) : Prop :=
  ∃ r, r ∈ rules ∧ r.lhs = nt ∧ r.prodId = p ∧ r.action = act ∧ la ∈ r.lookaheads

/-- Computable LL(2) dispatch table lookup mapping `(nt, (t₁, t₂))` to a unique
    `(ProdId × ActionKind)`. -/
def dispatch {Tok : Type} [DecidableEq Tok] (rules : List (Rule Tok))
    (nt : NonTerm) (la : Lookahead2 Tok) : Option (ProdId × ActionKind) :=
  match rules.find? (fun r => decide (r.lhs = nt) && decide (la ∈ r.lookaheads)) with
  | some r => some (r.prodId, r.action)
  | none   => none

/-- **Theorem 7 (LL(2) Uniqueness / Zero Ambiguity)**:
    If production lookahead sets for each nonterminal are pairwise disjoint,
    then for any nonterminal `nt` and 2-token lookahead `(t₁, t₂)`, at most one
    production ID and parser action can match (zero shift/reduce and zero
    reduce/reduce conflicts). -/
theorem ll2_unique_dispatch {Tok : Type} (rules : List (Rule Tok))
    (hDisj : PairwiseDisjoint rules) (nt : NonTerm) (la : Lookahead2 Tok)
    (p₁ p₂ : ProdId) (a₁ a₂ : ActionKind)
    (h₁ : Matches rules nt la p₁ a₁) (h₂ : Matches rules nt la p₂ a₂) :
    p₁ = p₂ ∧ a₁ = a₂ := by
  rcases h₁ with ⟨r₁, hr₁, hlhs₁, hp₁, ha₁, hla₁⟩
  rcases h₂ with ⟨r₂, hr₂, hlhs₂, hp₂, ha₂, hla₂⟩
  have hEq := hDisj r₁ hr₁ r₂ hr₂ (hlhs₁.trans hlhs₂.symm) ⟨la, hla₁, hla₂⟩
  exact ⟨hp₁.symm.trans (hEq.1.trans hp₂), ha₁.symm.trans (hEq.2.trans ha₂)⟩

/-- **Corollary 7a (Zero Shift/Reduce Conflict)**:
    No lookahead pair `(t₁, t₂)` can simultaneously trigger a `shift` and a `reduce`. -/
theorem ll2_no_shift_reduce_conflict {Tok : Type} (rules : List (Rule Tok))
    (hDisj : PairwiseDisjoint rules) (nt : NonTerm) (la : Lookahead2 Tok)
    (p₁ p₂ : ProdId)
    (hShift : Matches rules nt la p₁ .shift)
    (hReduce : Matches rules nt la p₂ .reduce) : False := by
  have ⟨_, hAct⟩ := ll2_unique_dispatch rules hDisj nt la p₁ p₂ .shift .reduce hShift hReduce
  cases hAct

/-- **Corollary 7b (Zero Reduce/Reduce Conflict)**:
    No lookahead pair `(t₁, t₂)` can match two distinct `reduce` productions. -/
theorem ll2_no_reduce_reduce_conflict {Tok : Type} (rules : List (Rule Tok))
    (hDisj : PairwiseDisjoint rules) (nt : NonTerm) (la : Lookahead2 Tok)
    (p₁ p₂ : ProdId)
    (h₁ : Matches rules nt la p₁ .reduce)
    (h₂ : Matches rules nt la p₂ .reduce) : p₁ = p₂ :=
  (ll2_unique_dispatch rules hDisj nt la p₁ p₂ .reduce .reduce h₁ h₂).1

/-- **Theorem 8 (Computable Dispatch Soundness)**:
    Whenever `dispatch rules nt la = some (p, act)`, `(p, act)` is a valid matching rule. -/
theorem dispatch_sound {Tok : Type} [DecidableEq Tok] (rules : List (Rule Tok))
    (nt : NonTerm) (la : Lookahead2 Tok) (p : ProdId) (act : ActionKind)
    (h : dispatch rules nt la = some (p, act)) :
    Matches rules nt la p act := by
  unfold dispatch at h
  cases hfind : rules.find? (fun r => decide (r.lhs = nt) && decide (la ∈ r.lookaheads)) with
  | none =>
    rw [hfind] at h
    cases h
  | some r =>
    rw [hfind] at h
    injection h with hpair
    injection hpair with hp ha
    have hmem : r ∈ rules := List.mem_of_find?_eq_some hfind
    have hpred := List.find?_some hfind
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hpred
    exact ⟨r, hmem, hpred.1, hp, ha, hpred.2⟩

/-- **Theorem 9 (Computable Dispatch Completeness & Determinism)**:
    Under `PairwiseDisjoint rules`, if `(p, act)` matches `(nt, la)`, then
    `dispatch rules nt la` MUST return `some (p, act)`. -/
theorem dispatch_complete {Tok : Type} [DecidableEq Tok] (rules : List (Rule Tok))
    (hDisj : PairwiseDisjoint rules) (nt : NonTerm) (la : Lookahead2 Tok)
    (p : ProdId) (act : ActionKind)
    (hMatch : Matches rules nt la p act) :
    dispatch rules nt la = some (p, act) := by
  rcases hMatch with ⟨r, hmem, hlhs, hp, ha, hla⟩
  have hpred : (decide (r.lhs = nt) && decide (la ∈ r.lookaheads)) = true := by
    simp [hlhs, hla]
  cases hfind : rules.find? (fun r => decide (r.lhs = nt) && decide (la ∈ r.lookaheads)) with
  | none =>
    have hfalse := List.find?_eq_none.mp hfind r hmem
    rw [hpred] at hfalse
    exact absurd rfl hfalse
  | some r' =>
    have hSound : Matches rules nt la r'.prodId r'.action := by
      apply dispatch_sound rules nt la r'.prodId r'.action
      unfold dispatch
      rw [hfind]
    have hEq := ll2_unique_dispatch rules hDisj nt la r'.prodId p r'.action act hSound
      ⟨r, hmem, hlhs, hp, ha, hla⟩
    unfold dispatch
    rw [hfind]
    dsimp only
    rw [hEq.1, hEq.2]

/-- **Theorem 10 (Exact Dispatch Equivalence)**:
    Under `PairwiseDisjoint rules`, computable `dispatch` is both sound and complete. -/
theorem dispatch_iff_matches {Tok : Type} [DecidableEq Tok] (rules : List (Rule Tok))
    (hDisj : PairwiseDisjoint rules) (nt : NonTerm) (la : Lookahead2 Tok)
    (p : ProdId) (act : ActionKind) :
    dispatch rules nt la = some (p, act) ↔ Matches rules nt la p act :=
  ⟨dispatch_sound rules nt la p act, dispatch_complete rules hDisj nt la p act⟩

/-- **Theorem 11 (Dispatch Table Order Independence)**:
    Any two pairwise-disjoint LL(2) tables containing the same set of rules
    produce identical dispatch decisions on every `(nt, la)`. -/
theorem dispatch_order_independent {Tok : Type} [DecidableEq Tok]
    (rules₁ rules₂ : List (Rule Tok))
    (hDisj₁ : PairwiseDisjoint rules₁) (hDisj₂ : PairwiseDisjoint rules₂)
    (hSame : ∀ r, r ∈ rules₁ ↔ r ∈ rules₂)
    (nt : NonTerm) (la : Lookahead2 Tok) :
    dispatch rules₁ nt la = dispatch rules₂ nt la := by
  cases h₁ : dispatch rules₁ nt la with
  | some pa =>
    have hm₁ := dispatch_sound rules₁ nt la pa.1 pa.2 h₁
    rcases hm₁ with ⟨r, hr₁, hlhs, hp, ha, hla⟩
    have hm₂ : Matches rules₂ nt la pa.1 pa.2 := ⟨r, (hSame r).mp hr₁, hlhs, hp, ha, hla⟩
    exact (dispatch_complete rules₂ hDisj₂ nt la pa.1 pa.2 hm₂).symm
  | none =>
    cases h₂ : dispatch rules₂ nt la with
    | none => rfl
    | some pa =>
      have hm₂ := dispatch_sound rules₂ nt la pa.1 pa.2 h₂
      rcases hm₂ with ⟨r, hr₂, hlhs, hp, ha, hla⟩
      have hm₁ : Matches rules₁ nt la pa.1 pa.2 := ⟨r, (hSame r).mpr hr₂, hlhs, hp, ha, hla⟩
      have hcontra := dispatch_complete rules₁ hDisj₁ nt la pa.1 pa.2 hm₁
      rw [h₁] at hcontra
      cases hcontra

/-! Concrete Gift LL(2) statement-head dispatch example (resolving `ident (` vs `ident =`
    with 2-token lookahead). -/

inductive GiftTok where
  | kwLet | kwVar | kwReturn | ident | eq | lparen | semi
  deriving Repr, DecidableEq

def giftStmtRules : List (Rule GiftTok) :=
  [ { lhs := 0, prodId := 1, action := .shift,  lookaheads := [(.kwLet, .ident)] }
  , { lhs := 0, prodId := 2, action := .shift,  lookaheads := [(.kwVar, .ident)] }
  , { lhs := 0, prodId := 3, action := .shift,  lookaheads := [(.ident, .eq)] }
  , { lhs := 0, prodId := 4, action := .shift,  lookaheads := [(.ident, .lparen)] }
  , { lhs := 0, prodId := 5, action := .reduce, lookaheads := [(.kwReturn, .semi), (.kwReturn, .ident)] }
  ]

/-- Machine-checked proof that `giftStmtRules` is LL(2) pairwise disjoint. -/
theorem giftStmtRules_disjoint : PairwiseDisjoint giftStmtRules := by
  intro r₁ hr₁ r₂ hr₂ _ ⟨la, hla₁, hla₂⟩
  simp only [giftStmtRules, List.mem_cons, List.not_mem_nil, or_false] at hr₁ hr₂
  rcases hr₁ with rfl | rfl | rfl | rfl | rfl <;>
    rcases hr₂ with rfl | rfl | rfl | rfl | rfl <;>
    simp_all

/-- Concrete deterministic dispatch check: `ident =` selects assignment (prod 3),
    while `ident (` selects call (prod 4). -/
theorem giftStmt_ident_disambiguated :
    dispatch giftStmtRules 0 (.ident, .eq) = some (3, .shift) ∧
    dispatch giftStmtRules 0 (.ident, .lparen) = some (4, .shift) := by
  decide

end GrammarLL2

end Gift12

/-! ============================================================================
    AXIOM VERIFICATION (`#print axioms` for every major theorem)
    ============================================================================ -/

#print axioms Gift12.CausalUI.evalTopo_glitch_free
#print axioms Gift12.CausalUI.evalTopo_input_preserved
#print axioms Gift12.CausalUI.evalTopo_is_glitch_free
#print axioms Gift12.CausalUI.glitch_free_unique
#print axioms Gift12.CausalUI.evalTopo_order_independent
#print axioms Gift12.CausalUI.strictRankSorted_nodup
#print axioms Gift12.CausalUI.single_pass_optimality
#print axioms Gift12.CausalUI.single_pass_exact_once
#print axioms Gift12.CausalUI.evalTopo_exact_work

#print axioms Gift12.ArenaABA.get_allocFresh
#print axioms Gift12.ArenaABA.free_live_advances_gen
#print axioms Gift12.ArenaABA.applyOp_preserves_gen_ge
#print axioms Gift12.ArenaABA.applyOps_preserves_gen_ge
#print axioms Gift12.ArenaABA.arena_zero_aba
#print axioms Gift12.ArenaABA.realloc_after_free_strict_gen
#print axioms Gift12.ArenaABA.free_preserves_other_slot

#print axioms Gift12.GrammarLL2.ll2_unique_dispatch
#print axioms Gift12.GrammarLL2.ll2_no_shift_reduce_conflict
#print axioms Gift12.GrammarLL2.ll2_no_reduce_reduce_conflict
#print axioms Gift12.GrammarLL2.dispatch_sound
#print axioms Gift12.GrammarLL2.dispatch_complete
#print axioms Gift12.GrammarLL2.dispatch_iff_matches
#print axioms Gift12.GrammarLL2.dispatch_order_independent
#print axioms Gift12.GrammarLL2.giftStmtRules_disjoint
#print axioms Gift12.GrammarLL2.giftStmt_ident_disambiguated
