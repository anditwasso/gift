-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-
  Gift43_LamportClocksAndVectorCausality.lean
  =============================================================================
  Lamport Logical Clocks & Mattern/Fidge Vector Clocks Causal Order Isomorphism
  Foundations of Distributed Causality & Gift's `LogicalMono`

  Pure Lean 4.36.0 core (no Mathlib, zero `sorry`, zero custom `axiom`, zero `admit`).

  Contents:
    1. Vector Clocks (`VC N`), pointwise partial order `vcLe`, strict order `vcLt`,
       concurrency `vcConcurrent`, join `vcJoin`, local tick `vcTick`, and receive `vcRecv`.
    2. Partial order, strict partial order, tick monotonicity, and join LUB theorems.
    3. Lamport Scalar Clocks (`LC`), `lcTick`, `lcMerge`, and monotonicity lemmas.
    4. Distributed Event Graph (`EventGraph`) and inductive `HappensBefore` (`→`).
    5. Lamport's Clock Condition (`lamport_clock_condition`) and acyclicity.
    6. Vector Clock Soundness (`vector_clock_soundness`) and Concurrent Detection
       (`vector_clock_concurrent_detection`).
    7. Canonical Mattern/Fidge Protocol, Completeness (`mattern_fidge_completeness`),
       and Full Causal Order Isomorphism (`mattern_fidge_isomorphism`,
       `mattern_fidge_concurrency_iff`).
    8. Gift `LogicalMono` bridge: coordinate-sum homomorphism (`vcSum`) from Vector Clocks
       to Lamport Clocks (`vcSum_strict_mono`, `logicalMono_of_vectorClock`).
    9. Axiom audit (`#print axioms`) for every major theorem.
-/

namespace Gift43.LamportClocksAndVectorCausality

/-! ## 1. Vector Clocks (`VC`) and Lattice / Order Operations -/

/-- A vector clock for a system of `N` processes maps each process ID to its logical counter. -/
def VC (N : Nat) : Type := Fin N → Nat

/-- The initial (all-zero) vector clock. -/
def vcZero (N : Nat) : VC N := fun _ => 0

/-- Pointwise partial order on vector clocks: `v₁ ≤ v₂` iff every coordinate satisfies `v₁ i ≤ v₂ i`. -/
def vcLe {N : Nat} (v₁ v₂ : VC N) : Prop :=
  ∀ i : Fin N, v₁ i ≤ v₂ i

/-- Strict causal order on vector clocks: `v₁ < v₂` iff `v₁ ≤ v₂` and at least one coordinate is strictly smaller. -/
def vcLt {N : Nat} (v₁ v₂ : VC N) : Prop :=
  vcLe v₁ v₂ ∧ ∃ i : Fin N, v₁ i < v₂ i

/-- Pointwise incomparability (concurrency) of two vector clocks. -/
def vcConcurrent {N : Nat} (v₁ v₂ : VC N) : Prop :=
  ¬ vcLe v₁ v₂ ∧ ¬ vcLe v₂ v₁

/-- Pointwise join (componentwise maximum) of two vector clocks. -/
def vcJoin {N : Nat} (v₁ v₂ : VC N) : VC N :=
  fun i => max (v₁ i) (v₂ i)

/-- Local tick on process `p`: increment coordinate `p` by 1, leaving all other coordinates unchanged. -/
def vcTick {N : Nat} (p : Fin N) (v : VC N) : VC N :=
  fun i => if i = p then v i + 1 else v i

/-- Receive-merge-and-tick update on process `p` upon receiving message clock `msgClock`. -/
def vcRecv {N : Nat} (p : Fin N) (localClock msgClock : VC N) : VC N :=
  vcTick p (vcJoin localClock msgClock)

/-! ## 2. Partial Order, Strict Order, Tick, and Join Semilattice Theorems -/

/-- Reflexivity of `vcLe`. -/
theorem vcLe_refl {N : Nat} (v : VC N) : vcLe v v := by
  intro i
  exact Nat.le_refl (v i)

/-- Antisymmetry of `vcLe`. -/
theorem vcLe_antisymm {N : Nat} {v₁ v₂ : VC N}
    (h₁₂ : vcLe v₁ v₂) (h₂₁ : vcLe v₂ v₁) : v₁ = v₂ := by
  funext i
  exact Nat.le_antisymm (h₁₂ i) (h₂₁ i)

/-- Transitivity of `vcLe`. -/
theorem vcLe_trans {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLe v₁ v₂) (h₂₃ : vcLe v₂ v₃) : vcLe v₁ v₃ := by
  intro i
  exact Nat.le_trans (h₁₂ i) (h₂₃ i)

/-- Bottom element: `vcZero` is below every vector clock. -/
theorem vcZero_le {N : Nat} (v : VC N) : vcLe (vcZero N) v := by
  intro i
  exact Nat.zero_le (v i)

/-- Irreflexivity of `vcLt` (acyclicity). -/
theorem vcLt_irrefl {N : Nat} (v : VC N) : ¬ vcLt v v := by
  rintro ⟨_, i, hi⟩
  exact Nat.lt_irrefl (v i) hi

/-- Transitivity of `vcLt`. -/
theorem vcLt_trans {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLt v₁ v₂) (h₂₃ : vcLt v₂ v₃) : vcLt v₁ v₃ := by
  rcases h₁₂ with ⟨hle₁₂, i, hlt₁₂⟩
  rcases h₂₃ with ⟨hle₂₃, _⟩
  exact ⟨vcLe_trans hle₁₂ hle₂₃, i, Nat.lt_of_lt_of_le hlt₁₂ (hle₂₃ i)⟩

/-- Asymmetry of `vcLt`. -/
theorem vcLt_asymm {N : Nat} {v₁ v₂ : VC N}
    (h₁₂ : vcLt v₁ v₂) : ¬ vcLt v₂ v₁ := by
  intro h₂₁
  exact vcLt_irrefl v₁ (vcLt_trans h₁₂ h₂₁)

/-- Mixed transitivity: `v₁ ≤ v₂` and `v₂ < v₃` implies `v₁ < v₃`. -/
theorem vcLt_of_le_of_lt {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLe v₁ v₂) (h₂₃ : vcLt v₂ v₃) : vcLt v₁ v₃ := by
  rcases h₂₃ with ⟨hle₂₃, i, hlt₂₃⟩
  exact ⟨vcLe_trans h₁₂ hle₂₃, i, Nat.lt_of_le_of_lt (h₁₂ i) hlt₂₃⟩

/-- Mixed transitivity: `v₁ < v₂` and `v₂ ≤ v₃` implies `v₁ < v₃`. -/
theorem vcLt_of_lt_of_le {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLt v₁ v₂) (h₂₃ : vcLe v₂ v₃) : vcLt v₁ v₃ := by
  rcases h₁₂ with ⟨hle₁₂, i, hlt₁₂⟩
  exact ⟨vcLe_trans hle₁₂ h₂₃, i, Nat.lt_of_lt_of_le hlt₁₂ (h₂₃ i)⟩

/-- Strict order implies inequality. -/
theorem vcLt_ne {N : Nat} {v₁ v₂ : VC N} (h : vcLt v₁ v₂) : v₁ ≠ v₂ := by
  intro heq
  subst heq
  exact vcLt_irrefl v₁ h

/-- Characterization of `vcLt` as `vcLe` plus inequality. -/
theorem vcLt_of_le_of_ne {N : Nat} {v₁ v₂ : VC N}
    (hle : vcLe v₁ v₂) (hne : v₁ ≠ v₂) : vcLt v₁ v₂ := by
  refine ⟨hle, Classical.byContradiction fun hno => ?_⟩
  apply hne
  apply vcLe_antisymm hle
  intro i
  have hnotlt : ¬ (v₁ i < v₂ i) := fun hlt => hno ⟨i, hlt⟩
  exact Nat.le_of_not_lt hnotlt

/-- Local tick strictly advances the vector clock: `v < vcTick p v`. -/
theorem vcTick_strict_gt {N : Nat} (p : Fin N) (v : VC N) : vcLt v (vcTick p v) := by
  refine ⟨?_, p, ?_⟩
  · intro i
    unfold vcTick
    split
    · exact Nat.le_succ (v i)
    · exact Nat.le_refl (v i)
  · unfold vcTick
    simp

/-- Coordinate evaluation of `vcTick` at the ticked process `p`. -/
theorem vcTick_self {N : Nat} (p : Fin N) (v : VC N) : vcTick p v p = v p + 1 := by
  unfold vcTick
  simp

/-- Coordinate evaluation of `vcTick` at any other process `i ≠ p`. -/
theorem vcTick_other {N : Nat} {p i : Fin N} (h : i ≠ p) (v : VC N) :
    vcTick p v i = v i := by
  unfold vcTick
  simp [h]

/-- `vcJoin` is an upper bound on its left argument. -/
theorem vcJoin_le_left {N : Nat} (v₁ v₂ : VC N) : vcLe v₁ (vcJoin v₁ v₂) := by
  intro i
  exact Nat.le_max_left (v₁ i) (v₂ i)

/-- `vcJoin` is an upper bound on its right argument. -/
theorem vcJoin_le_right {N : Nat} (v₁ v₂ : VC N) : vcLe v₂ (vcJoin v₁ v₂) := by
  intro i
  exact Nat.le_max_right (v₁ i) (v₂ i)

/-- `vcJoin` is the least upper bound (join) of two vector clocks. -/
theorem vcJoin_lub {N : Nat} (v₁ v₂ : VC N) :
    vcLe v₁ (vcJoin v₁ v₂) ∧
    vcLe v₂ (vcJoin v₁ v₂) ∧
    ∀ u : VC N, vcLe v₁ u → vcLe v₂ u → vcLe (vcJoin v₁ v₂) u := by
  refine ⟨vcJoin_le_left v₁ v₂, vcJoin_le_right v₁ v₂, ?_⟩
  intro u h₁ h₂ i
  unfold vcJoin
  exact Nat.max_le.mpr ⟨h₁ i, h₂ i⟩

/-- Commutativity of `vcJoin`. -/
theorem vcJoin_comm {N : Nat} (v₁ v₂ : VC N) : vcJoin v₁ v₂ = vcJoin v₂ v₁ := by
  funext i
  unfold vcJoin
  exact Nat.max_comm (v₁ i) (v₂ i)

/-- Associativity of `vcJoin`. -/
theorem vcJoin_assoc {N : Nat} (v₁ v₂ v₃ : VC N) :
    vcJoin (vcJoin v₁ v₂) v₃ = vcJoin v₁ (vcJoin v₂ v₃) := by
  funext i
  unfold vcJoin
  exact Nat.max_assoc (v₁ i) (v₂ i) (v₃ i)

/-- Idempotence of `vcJoin`. -/
theorem vcJoin_idem {N : Nat} (v : VC N) : vcJoin v v = v := by
  funext i
  unfold vcJoin
  exact Nat.max_self (v i)

/-- Receive update strictly advances past both the local clock and the message clock. -/
theorem vcRecv_gt_local {N : Nat} (p : Fin N) (localClock msgClock : VC N) :
    vcLt localClock (vcRecv p localClock msgClock) :=
  vcLt_of_le_of_lt (vcJoin_le_left localClock msgClock)
    (vcTick_strict_gt p (vcJoin localClock msgClock))

theorem vcRecv_gt_msg {N : Nat} (p : Fin N) (localClock msgClock : VC N) :
    vcLt msgClock (vcRecv p localClock msgClock) :=
  vcLt_of_le_of_lt (vcJoin_le_right localClock msgClock)
    (vcTick_strict_gt p (vcJoin localClock msgClock))

/-! ## 3. Lamport Scalar Clocks (`LC`) -/

/-- A Lamport scalar logical clock. -/
abbrev LC : Type := Nat

/-- Local tick on a Lamport scalar clock: increments the counter by 1. -/
def lcTick (c : LC) : LC := c + 1

/-- Merge on a Lamport scalar clock: takes the maximum of two clocks and ticks by 1. -/
def lcMerge (c₁ c₂ : LC) : LC := max c₁ c₂ + 1

theorem lcTick_gt (c : LC) : c < lcTick c :=
  Nat.lt_succ_self c

theorem lcMerge_gt_left (c₁ c₂ : LC) : c₁ < lcMerge c₁ c₂ :=
  Nat.lt_succ_of_le (Nat.le_max_left c₁ c₂)

theorem lcMerge_gt_right (c₁ c₂ : LC) : c₂ < lcMerge c₁ c₂ :=
  Nat.lt_succ_of_le (Nat.le_max_right c₁ c₂)

theorem lcMerge_ge_tick_left (c₁ c₂ : LC) : lcTick c₁ ≤ lcMerge c₁ c₂ :=
  Nat.succ_le_succ (Nat.le_max_left c₁ c₂)

theorem lcMerge_ge_tick_right (c₁ c₂ : LC) : lcTick c₂ ≤ lcMerge c₁ c₂ :=
  Nat.succ_le_succ (Nat.le_max_right c₁ c₂)

/-! ## 4. Distributed Event Graph and Happens-Before Relation -/

/-- A distributed event graph over `N` processes and an abstract event type `E`. -/
structure EventGraph (N : Nat) (E : Type) where
  /-- The process on which each event executes. -/
  proc : E → Fin N
  /-- Local process-order edge: `localNext e₁ e₂` means `e₁` precedes `e₂` on the same process. -/
  localNext : E → E → Prop
  /-- Local edges connect events on the same process. -/
  localNext_same_proc : ∀ {e₁ e₂}, localNext e₁ e₂ → proc e₁ = proc e₂
  /-- Message causality edge: `msgEdge s r` means `s` sends a message received by `r`. -/
  msgEdge : E → E → Prop

/-- Lamport's happens-before relation (`e₁ → e₂`): the transitive closure of local order and message edges. -/
inductive HappensBefore {N : Nat} {E : Type} (G : EventGraph N E) : E → E → Prop where
  | local_step {e₁ e₂ : E} : G.localNext e₁ e₂ → HappensBefore G e₁ e₂
  | msg_step {s r : E} : G.msgEdge s r → HappensBefore G s r
  | trans {e₁ e₂ e₃ : E} : HappensBefore G e₁ e₂ → HappensBefore G e₂ e₃ → HappensBefore G e₁ e₃

/-- Strict concurrency (`e₁ ∥ e₂`): neither event causally precedes the other. -/
def Concurrent {N : Nat} {E : Type} (G : EventGraph N E) (e₁ e₂ : E) : Prop :=
  ¬ HappensBefore G e₁ e₂ ∧ ¬ HappensBefore G e₂ e₁

/-! ## 5. Lamport's Clock Condition -/

/-- A Lamport scalar clock assignment satisfying the local tick and message merge rules. -/
structure LamportAssignment {N : Nat} {E : Type} (G : EventGraph N E) where
  lc : E → LC
  /-- Local rule: along a local edge `e₁ → e₂`, `lc e₂ ≥ lcTick (lc e₁)`. -/
  local_rule : ∀ {e₁ e₂}, G.localNext e₁ e₂ → lcTick (lc e₁) ≤ lc e₂
  /-- Message rule: along a message edge `s → r`, `lc r ≥ lcTick (lc s)` (e.g. via `lcMerge`). -/
  msg_rule : ∀ {s r}, G.msgEdge s r → lcTick (lc s) ≤ lc r

/-- **Lamport's Clock Condition (1978)**:
    If event `e₁` happens before `e₂`, then `lc e₁ < lc e₂`. -/
theorem lamport_clock_condition {N : Nat} {E : Type} {G : EventGraph N E}
    (L : LamportAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    L.lc e₁ < L.lc e₂ := by
  induction h with
  | local_step hloc =>
    exact Nat.lt_of_lt_of_le (lcTick_gt _) (L.local_rule hloc)
  | msg_step hmsg =>
    exact Nat.lt_of_lt_of_le (lcTick_gt _) (L.msg_rule hmsg)
  | trans _ _ ih₁ ih₂ =>
    exact Nat.lt_trans ih₁ ih₂

/-- Corollary: any event graph admitting a valid Lamport clock is causally acyclic. -/
theorem happensBefore_irrefl_of_lamport {N : Nat} {E : Type} {G : EventGraph N E}
    (L : LamportAssignment G) (e : E) : ¬ HappensBefore G e e := by
  intro h
  exact Nat.lt_irrefl (L.lc e) (lamport_clock_condition L h)

/-! ## 6. Vector Clock Protocol Soundness & Concurrent Detection -/

/-- A Vector Clock assignment satisfying the Mattern/Fidge protocol monotonicity rules. -/
structure VectorClockAssignment {N : Nat} {E : Type} (G : EventGraph N E) where
  vc : E → VC N
  /-- Local rule: along a local edge `e₁ → e₂`, `e₂` ticks at `proc e₂` (and may also merge a message). -/
  local_rule : ∀ {e₁ e₂}, G.localNext e₁ e₂ → vcLe (vcTick (G.proc e₂) (vc e₁)) (vc e₂)
  /-- Message rule: along a message edge `s → r`, `r` merges `vc s` and ticks at `proc r`. -/
  msg_rule : ∀ {s r}, G.msgEdge s r → vcLe (vcTick (G.proc r) (vc s)) (vc r)

/-- **Vector Clock Soundness**:
    If `e₁` happens before `e₂`, then `vc e₁ < vc e₂` strictly in the pointwise vector clock order. -/
theorem vector_clock_soundness {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    vcLt (V.vc e₁) (V.vc e₂) := by
  induction h with
  | local_step hloc =>
    exact vcLt_of_lt_of_le (vcTick_strict_gt (G.proc _) (V.vc _)) (V.local_rule hloc)
  | msg_step hmsg =>
    exact vcLt_of_lt_of_le (vcTick_strict_gt (G.proc _) (V.vc _)) (V.msg_rule hmsg)
  | trans _ _ ih₁ ih₂ =>
    exact vcLt_trans ih₁ ih₂

/-- **Vector Clock Concurrent Detection**:
    If `vc e₁` and `vc e₂` are incomparable (`¬ vcLe (vc e₁) (vc e₂) ∧ ¬ vcLe (vc e₂) (vc e₁)`),
    then `e₁` and `e₂` are strictly concurrent (`¬ HappensBefore e₁ e₂ ∧ ¬ HappensBefore e₂ e₁`). -/
theorem vector_clock_concurrent_detection {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E}
    (hinc : ¬ vcLe (V.vc e₁) (V.vc e₂) ∧ ¬ vcLe (V.vc e₂) (V.vc e₁)) :
    ¬ HappensBefore G e₁ e₂ ∧ ¬ HappensBefore G e₂ e₁ := by
  constructor
  · intro h12
    exact hinc.1 (vector_clock_soundness V h12).1
  · intro h21
    exact hinc.2 (vector_clock_soundness V h21).1

/-- Corollary: any event graph admitting a valid Vector Clock assignment is causally acyclic. -/
theorem happensBefore_irrefl_of_vc {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) (e : E) : ¬ HappensBefore G e e := by
  intro h
  exact vcLt_irrefl (V.vc e) (vector_clock_soundness V h)

/-! ## 7. Mattern/Fidge Completeness & Full Causal Order Isomorphism -/

private theorem le_max_or {a b c : Nat} (h : a ≤ max b c) : a ≤ b ∨ a ≤ c := by
  rcases Nat.le_total b c with hbc | hcb
  · rw [Nat.max_eq_right hbc] at h
    exact Or.inr h
  · rw [Nat.max_eq_left hcb] at h
    exact Or.inl h

/-- Exact event transition kind in a canonical Mattern/Fidge Vector Clock execution. -/
inductive CanonicalStep {N : Nat} {E : Type} (G : EventGraph N E)
    (vc : E → VC N) (rank : E → Nat) (e : E) : Prop where
  /-- Initial local event on `G.proc e` with no predecessors. -/
  | init :
      vc e = vcTick (G.proc e) (vcZero N) →
      CanonicalStep G vc rank e
  /-- Subsequent local (or send) event on `G.proc e` following local predecessor `prev`. -/
  | local_ev (prev : E) :
      G.localNext prev e →
      rank prev < rank e →
      vc e = vcTick (G.proc e) (vc prev) →
      CanonicalStep G vc rank e
  /-- First event on `G.proc e` that is a message receive from `sender`. -/
  | recv_init (sender : E) :
      G.msgEdge sender e →
      rank sender < rank e →
      vc e = vcTick (G.proc e) (vc sender) →
      CanonicalStep G vc rank e
  /-- Receive event on `G.proc e` with both local predecessor `prev` and message sender `sender`. -/
  | recv_local (prev sender : E) :
      G.localNext prev e →
      G.msgEdge sender e →
      rank prev < rank e →
      rank sender < rank e →
      vc e = vcRecv (G.proc e) (vc prev) (vc sender) →
      CanonicalStep G vc rank e

/-- A canonical (tight) Mattern/Fidge Vector Clock execution. -/
structure CanonicalVectorClock {N : Nat} {E : Type} (G : EventGraph N E)
    extends VectorClockAssignment G where
  /-- A topological rank witnessing well-foundedness of causal dependencies. -/
  rank : E → Nat
  /-- Every event's own coordinate is strictly positive (at least 1). -/
  own_pos : ∀ e : E, 0 < vc e (G.proc e)
  /-- Events on the same process are totally ordered by their own coordinate. -/
  local_total : ∀ {e₁ e₂ : E},
      G.proc e₁ = G.proc e₂ →
      vc e₁ (G.proc e₁) ≤ vc e₂ (G.proc e₁) →
      e₁ = e₂ ∨ HappensBefore G e₁ e₂
  /-- Every event's vector clock is computed by one of the four canonical protocol transitions. -/
  step_exact : ∀ e : E, CanonicalStep G vc rank e

/-- Helper lemma: Mattern/Fidge single-coordinate causal test proved by strong induction on `rank e₂`. -/
theorem mattern_fidge_coord_implies_causal_aux {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) :
    ∀ (k : Nat) (e₁ e₂ : E),
      C.rank e₂ ≤ k →
      C.vc e₁ (G.proc e₁) ≤ C.vc e₂ (G.proc e₁) →
      e₁ = e₂ ∨ HappensBefore G e₁ e₂ := by
  intro k
  induction k with
  | zero =>
    intro e₁ e₂ hrank hle
    by_cases hp : G.proc e₁ = G.proc e₂
    · exact C.local_total hp hle
    · cases C.step_exact e₂ with
      | init hvc =>
        have hpos := C.own_pos e₁
        rw [hvc, vcTick_other hp] at hle
        unfold vcZero at hle
        omega
      | local_ev prev _ hlt _ => omega
      | recv_init sender _ hlt _ => omega
      | recv_local prev _ _ _ hlt _ _ => omega
  | succ k ih =>
    intro e₁ e₂ hrank hle
    by_cases hp : G.proc e₁ = G.proc e₂
    · exact C.local_total hp hle
    · cases C.step_exact e₂ with
      | init hvc =>
        have hpos := C.own_pos e₁
        rw [hvc, vcTick_other hp] at hle
        unfold vcZero at hle
        omega
      | local_ev prev hloc hlt hvc =>
        rw [hvc, vcTick_other hp] at hle
        have hprev := ih e₁ prev (by omega) hle
        right
        rcases hprev with rfl | hhb
        · exact HappensBefore.local_step hloc
        · exact HappensBefore.trans hhb (HappensBefore.local_step hloc)
      | recv_init sender hmsg hlt hvc =>
        rw [hvc, vcTick_other hp] at hle
        have hsend := ih e₁ sender (by omega) hle
        right
        rcases hsend with rfl | hhb
        · exact HappensBefore.msg_step hmsg
        · exact HappensBefore.trans hhb (HappensBefore.msg_step hmsg)
      | recv_local prev sender hloc hmsg hlt₁ hlt₂ hvc =>
        unfold vcRecv at hvc
        rw [hvc, vcTick_other hp] at hle
        unfold vcJoin at hle
        right
        rcases le_max_or hle with hle_prev | hle_send
        · rcases ih e₁ prev (by omega) hle_prev with rfl | hhb
          · exact HappensBefore.local_step hloc
          · exact HappensBefore.trans hhb (HappensBefore.local_step hloc)
        · rcases ih e₁ sender (by omega) hle_send with rfl | hhb
          · exact HappensBefore.msg_step hmsg
          · exact HappensBefore.trans hhb (HappensBefore.msg_step hmsg)

/-- **Mattern/Fidge Single-Coordinate Characterization**:
    `vc e₁ (proc e₁) ≤ vc e₂ (proc e₁)` implies `e₁ = e₂ ∨ HappensBefore G e₁ e₂`. -/
theorem mattern_fidge_coord_test {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E}
    (hle : C.vc e₁ (G.proc e₁) ≤ C.vc e₂ (G.proc e₁)) :
    e₁ = e₂ ∨ HappensBefore G e₁ e₂ :=
  mattern_fidge_coord_implies_causal_aux C (C.rank e₂) e₁ e₂ (Nat.le_refl _) hle

/-- **Mattern/Fidge Completeness**:
    If `vcLt (vc e₁) (vc e₂)`, then `HappensBefore G e₁ e₂`. -/
theorem mattern_fidge_completeness {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E}
    (hlt : vcLt (C.vc e₁) (C.vc e₂)) :
    HappensBefore G e₁ e₂ := by
  have hle : C.vc e₁ (G.proc e₁) ≤ C.vc e₂ (G.proc e₁) := hlt.1 (G.proc e₁)
  rcases mattern_fidge_coord_test C hle with rfl | hhb
  · exact False.elim (vcLt_irrefl (C.vc e₁) hlt)
  · exact hhb

/-- **Mattern/Fidge Causal Order Isomorphism (1988 / 1989)**:
    In any canonical Vector Clock execution, happens-before is isomorphic to strict vector-clock order:
    `HappensBefore G e₁ e₂ ↔ vcLt (vc e₁) (vc e₂)`. -/
theorem mattern_fidge_isomorphism {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) (e₁ e₂ : E) :
    HappensBefore G e₁ e₂ ↔ vcLt (C.vc e₁) (C.vc e₂) :=
  ⟨vector_clock_soundness C.toVectorClockAssignment, mattern_fidge_completeness C⟩

/-- **Exact Concurrency Isomorphism**:
    For any two distinct events `e₁ ≠ e₂` in a canonical Vector Clock execution,
    they are concurrent iff their vector clocks are incomparable. -/
theorem mattern_fidge_concurrency_iff {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E} (hne : e₁ ≠ e₂) :
    Concurrent G e₁ e₂ ↔ vcConcurrent (C.vc e₁) (C.vc e₂) := by
  constructor
  · rintro ⟨h12, h21⟩
    constructor
    · intro hle12
      rcases mattern_fidge_coord_test C (hle12 (G.proc e₁)) with heq | hhb
      · exact hne heq
      · exact h12 hhb
    · intro hle21
      rcases mattern_fidge_coord_test C (hle21 (G.proc e₂)) with heq | hhb
      · exact hne heq.symm
      · exact h21 hhb
  · exact vector_clock_concurrent_detection C.toVectorClockAssignment

/-! ## 8. Gift's `LogicalMono`: Vector-to-Lamport Homomorphism -/

/-- Sum of the first `k` coordinates of a function `Nat → Nat`. -/
def sumPrefix (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => sumPrefix f k + f k

theorem sumPrefix_le {f g : Nat → Nat} :
    ∀ k, (∀ i < k, f i ≤ g i) → sumPrefix f k ≤ sumPrefix g k
  | 0, _ => Nat.le_refl 0
  | k + 1, h => by
    unfold sumPrefix
    have ih := sumPrefix_le k (fun i hi => h i (Nat.lt_succ_of_lt hi))
    have hk := h k (Nat.lt_succ_self k)
    omega

theorem sumPrefix_lt {f g : Nat → Nat} :
    ∀ k, (∀ i < k, f i ≤ g i) → (∃ j < k, f j < g j) →
      sumPrefix f k < sumPrefix g k
  | 0, _, ⟨_, hj, _⟩ => False.elim (Nat.not_lt_zero _ hj)
  | k + 1, hle, ⟨j, hj, hlt⟩ => by
    unfold sumPrefix
    by_cases hjk : j = k
    · rw [hjk] at hlt
      have ih := sumPrefix_le k (fun i hi => hle i (Nat.lt_succ_of_lt hi))
      omega
    · have hj' : j < k := by omega
      have ih := sumPrefix_lt k (fun i hi => hle i (Nat.lt_succ_of_lt hi)) ⟨j, hj', hlt⟩
      have hk := hle k (Nat.lt_succ_self k)
      omega

/-- Coordinate sum of a vector clock `VC N` (projects a vector clock to a Lamport scalar clock). -/
def vcSum {N : Nat} (v : VC N) : LC :=
  sumPrefix (fun i => if h : i < N then v ⟨i, h⟩ else 0) N

/-- `vcSum` is strictly monotone with respect to `vcLt`. -/
theorem vcSum_strict_mono {N : Nat} {v₁ v₂ : VC N} (h : vcLt v₁ v₂) :
    vcSum v₁ < vcSum v₂ := by
  rcases h with ⟨hle, j, hlt⟩
  unfold vcSum
  apply sumPrefix_lt N
  · intro i hi
    simp only [hi, dite_true]
    exact hle ⟨i, hi⟩
  · refine ⟨j.val, j.isLt, ?_⟩
    simp only [j.isLt, dite_true]
    exact hlt

/-- Every Vector Clock assignment canonically induces a valid Lamport Clock assignment via `vcSum`. -/
def lamportOfVectorClock {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) : LamportAssignment G where
  lc e := vcSum (V.vc e)
  local_rule := by
    intro e₁ e₂ hloc
    have hlt : vcLt (V.vc e₁) (V.vc e₂) :=
      vcLt_of_lt_of_le (vcTick_strict_gt (G.proc e₂) (V.vc e₁)) (V.local_rule hloc)
    exact Nat.succ_le_of_lt (vcSum_strict_mono hlt)
  msg_rule := by
    intro s r hmsg
    have hlt : vcLt (V.vc s) (V.vc r) :=
      vcLt_of_lt_of_le (vcTick_strict_gt (G.proc r) (V.vc s)) (V.msg_rule hmsg)
    exact Nat.succ_le_of_lt (vcSum_strict_mono hlt)

/-- Gift's `LogicalMono` monotonicity invariant: every causal path strictly advances both
    the vector clock and its induced scalar Lamport clock. -/
theorem logicalMono_of_vectorClock {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    vcLt (V.vc e₁) (V.vc e₂) ∧ vcSum (V.vc e₁) < vcSum (V.vc e₂) :=
  ⟨vector_clock_soundness V h, lamport_clock_condition (lamportOfVectorClock V) h⟩

end Gift43.LamportClocksAndVectorCausality

/-! ## 9. Axiom Audit (`#print axioms`) -/

#print axioms Gift43.LamportClocksAndVectorCausality.vcLe_refl
#print axioms Gift43.LamportClocksAndVectorCausality.vcLe_antisymm
#print axioms Gift43.LamportClocksAndVectorCausality.vcLe_trans
#print axioms Gift43.LamportClocksAndVectorCausality.vcLt_irrefl
#print axioms Gift43.LamportClocksAndVectorCausality.vcLt_trans
#print axioms Gift43.LamportClocksAndVectorCausality.vcTick_strict_gt
#print axioms Gift43.LamportClocksAndVectorCausality.vcJoin_lub
#print axioms Gift43.LamportClocksAndVectorCausality.lamport_clock_condition
#print axioms Gift43.LamportClocksAndVectorCausality.vector_clock_soundness
#print axioms Gift43.LamportClocksAndVectorCausality.vector_clock_concurrent_detection
#print axioms Gift43.LamportClocksAndVectorCausality.mattern_fidge_completeness
#print axioms Gift43.LamportClocksAndVectorCausality.mattern_fidge_isomorphism
#print axioms Gift43.LamportClocksAndVectorCausality.mattern_fidge_concurrency_iff
#print axioms Gift43.LamportClocksAndVectorCausality.vcSum_strict_mono
#print axioms Gift43.LamportClocksAndVectorCausality.logicalMono_of_vectorClock
