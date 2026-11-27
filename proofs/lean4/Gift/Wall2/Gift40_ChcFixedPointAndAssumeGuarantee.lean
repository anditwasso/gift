-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-!
# Gift40: Knaster-Tarski Fixed Points, Constrained Horn Clauses (CHC / Spacer) Inductive Invariant Soundness, and Compositional Assume-Guarantee Circular Induction

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`, zero custom axioms).

## Contents
1. **Knaster-Tarski Complete Lattice Fixed-Point Theory** on predicate lattices `α → Prop`:
   - `lfp` (least fixed point) and `gfp` (greatest fixed point)
   - `knaster_tarski_lfp_least`, `knaster_tarski_lfp_fixedpoint_iff`, `knaster_tarski_lfp_fixedpoint`
   - `knaster_tarski_gfp_greatest`, `knaster_tarski_gfp_fixedpoint_iff`, `knaster_tarski_gfp_fixedpoint`
2. **Constrained Horn Clause (CHC / Spacer) Inductive Invariant Verification**:
   - Transition systems `(Init, Trans, Bad)` and inductive reachability `Reach`
   - `chc_inductive_invariant_sound`: soundness of 3-clause CHC inductive invariants
   - `reach_iff_lfp_postOp`: exact characterization of `Reach` as the Knaster-Tarski `lfp` of `postOp`
   - `chc_sound_via_knaster_tarski` & `chc_complete`: soundness via LFP and semantic completeness
   - `spacer_frame_inductive_sound`: Spacer/IC3 frame-convergence soundness
3. **Compositional Assume-Guarantee Circular Induction**:
   - `assume_guarantee_circular_sound`: breaking symmetric circular `A ▷ B` and `B ▷ A` via step-indexed strong induction
   - `assume_guarantee_asymmetric_sound`: McMillan-style asymmetric rule (`< n` vs `≤ n`)
   - `assume_guarantee_stateful_sound`: stateful components assuming both self and environment history `< n`
   - `assume_guarantee_n_component_sound`: generalization to `N` mutually dependent components
4. **End-to-End Instantiated Examples** verified against the theorems above.
-/

namespace Gift40

/-! ============================================================================
SECTION 1: Knaster-Tarski Least and Greatest Fixed Points on `(α → Prop)`
============================================================================ -/

/-- A predicate transformer `F` is monotone if it preserves pointwise implication. -/
def Monotone {α : Type u} (F : (α → Prop) → (α → Prop)) : Prop :=
  ∀ P Q : α → Prop, (∀ x, P x → Q x) → ∀ x, F P x → F Q x

/-- `P` is a pre-fixed point of `F` if `F P ⊆ P`. -/
def IsPreFixedPoint {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop) : Prop :=
  ∀ x, F P x → P x

/-- `P` is a post-fixed point of `F` if `P ⊆ F P`. -/
def IsPostFixedPoint {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop) : Prop :=
  ∀ x, P x → F P x

/-- Knaster-Tarski least fixed point: intersection of all pre-fixed points of `F`. -/
def lfp {α : Type u} (F : (α → Prop) → (α → Prop)) (x : α) : Prop :=
  ∀ P : α → Prop, (∀ y, F P y → P y) → P x

/-- Knaster-Tarski greatest fixed point: union of all post-fixed points of `F`. -/
def gfp {α : Type u} (F : (α → Prop) → (α → Prop)) (x : α) : Prop :=
  ∃ P : α → Prop, (∀ y, P y → F P y) ∧ P x

/-- `lfp F` is below every pre-fixed point `P` of `F` (induction principle). -/
theorem knaster_tarski_lfp_least
    {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop)
    (hPre : ∀ y, F P y → P y) :
    ∀ x, lfp F x → P x :=
  fun _ hx => hx P hPre

/-- For monotone `F`, `lfp F` is itself a pre-fixed point: `F (lfp F) ⊆ lfp F`. -/
theorem knaster_tarski_lfp_prefixed
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (lfp F) x → lfp F x := by
  intro x hFx P hPre
  apply hPre x
  exact hMono (lfp F) P (knaster_tarski_lfp_least F P hPre) x hFx

/-- For monotone `F`, `lfp F` is a post-fixed point: `lfp F ⊆ F (lfp F)`. -/
theorem knaster_tarski_lfp_postfixed
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, lfp F x → F (lfp F) x := by
  intro x hx
  apply hx (F (lfp F))
  intro y hFFy
  exact hMono (F (lfp F)) (lfp F) (knaster_tarski_lfp_prefixed F hMono) y hFFy

/-- Pointwise Knaster-Tarski least fixed point theorem (axiom-free). -/
theorem knaster_tarski_lfp_fixedpoint_iff
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (lfp F) x ↔ lfp F x :=
  fun x => ⟨knaster_tarski_lfp_prefixed F hMono x, knaster_tarski_lfp_postfixed F hMono x⟩

/-- Extensional Knaster-Tarski least fixed point theorem: `F (lfp F) = lfp F`. -/
theorem knaster_tarski_lfp_fixedpoint
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    F (lfp F) = lfp F :=
  funext fun x => propext (knaster_tarski_lfp_fixedpoint_iff F hMono x)

/-- `gfp F` contains every post-fixed point `P` of `F` (coinduction principle). -/
theorem knaster_tarski_gfp_greatest
    {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop)
    (hPost : ∀ y, P y → F P y) :
    ∀ x, P x → gfp F x :=
  fun _ hx => ⟨P, hPost, hx⟩

/-- For monotone `F`, `gfp F` is a post-fixed point: `gfp F ⊆ F (gfp F)`. -/
theorem knaster_tarski_gfp_postfixed
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, gfp F x → F (gfp F) x := by
  intro x ⟨P, hPost, hPx⟩
  exact hMono P (gfp F) (knaster_tarski_gfp_greatest F P hPost) x (hPost x hPx)

/-- For monotone `F`, `gfp F` is a pre-fixed point: `F (gfp F) ⊆ gfp F`. -/
theorem knaster_tarski_gfp_prefixed
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (gfp F) x → gfp F x := by
  intro x hFx
  refine ⟨F (gfp F), ?_, hFx⟩
  intro y hFy
  exact hMono (gfp F) (F (gfp F)) (knaster_tarski_gfp_postfixed F hMono) y hFy

/-- Pointwise Knaster-Tarski greatest fixed point theorem (axiom-free). -/
theorem knaster_tarski_gfp_fixedpoint_iff
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (gfp F) x ↔ gfp F x :=
  fun x => ⟨knaster_tarski_gfp_prefixed F hMono x, knaster_tarski_gfp_postfixed F hMono x⟩

/-- Extensional Knaster-Tarski greatest fixed point theorem: `F (gfp F) = gfp F`. -/
theorem knaster_tarski_gfp_fixedpoint
    {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    F (gfp F) = gfp F :=
  funext fun x => propext (knaster_tarski_gfp_fixedpoint_iff F hMono x)


/-! ============================================================================
SECTION 2: CHC / Spacer Inductive Invariant Soundness & Completeness
============================================================================ -/

/-- A state transition system with initial states, transition relation, and bad states. -/
structure TransitionSystem (State : Type u) where
  Init  : State → Prop
  Trans : State → State → Prop
  Bad   : State → Prop

/-- Inductive reachable state set of a transition system. -/
inductive Reach {State : Type u} (ts : TransitionSystem State) : State → Prop where
  | init {s : State} : ts.Init s → Reach ts s
  | step {s s' : State} : Reach ts s → ts.Trans s s' → Reach ts s'

/-- A Constrained Horn Clause (CHC) solution is an inductive invariant separating
    `Init` (closed under `Trans`) from `Bad`. -/
structure ChcSolution {State : Type u} (ts : TransitionSystem State) where
  Inv   : State → Prop
  init  : ∀ s, ts.Init s → Inv s
  trans : ∀ s s', Inv s → ts.Trans s s' → Inv s'
  safe  : ∀ s, Inv s → ¬ ts.Bad s

/-- Every reachable state satisfies any inductive invariant (clauses 1 and 2). -/
theorem reach_implies_inv
    {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hInit : ∀ s, ts.Init s → Inv s)
    (hTrans : ∀ s s', Inv s → ts.Trans s s' → Inv s') :
    ∀ s, Reach ts s → Inv s := by
  intro s hReach
  induction hReach with
  | init hI => exact hInit _ hI
  | step _ hT ih => exact hTrans _ _ ih hT

/-- **CHC Inductive Invariant Soundness**:
    If `Inv` satisfies the 3 CHC clauses:
    (1) `∀ s, Init s → Inv s`
    (2) `∀ s s', Inv s → Trans s s' → Inv s'`
    (3) `∀ s, Inv s → ¬ Bad s`
    then no reachable state is `Bad` (`∀ s, Reach ts s → ¬ Bad s`). -/
theorem chc_inductive_invariant_sound
    {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hInit : ∀ s, ts.Init s → Inv s)
    (hTrans : ∀ s s', Inv s → ts.Trans s s' → Inv s')
    (hSafe : ∀ s, Inv s → ¬ ts.Bad s) :
    ∀ s, Reach ts s → ¬ ts.Bad s :=
  fun s hReach => hSafe s (reach_implies_inv ts Inv hInit hTrans s hReach)

/-- Packaged version taking a `ChcSolution`. -/
theorem chc_solution_sound
    {State : Type u} {ts : TransitionSystem State} (sol : ChcSolution ts) :
    ∀ s, Reach ts s → ¬ ts.Bad s :=
  chc_inductive_invariant_sound ts sol.Inv sol.init sol.trans sol.safe

/-- One-step post-image operator `postOp ts P s' := Init s' ∨ ∃ s, P s ∧ Trans s s'`. -/
def postOp {State : Type u} (ts : TransitionSystem State) (P : State → Prop) (s' : State) : Prop :=
  ts.Init s' ∨ ∃ s, P s ∧ ts.Trans s s'

/-- `postOp ts` is monotone on `State → Prop`. -/
theorem postOp_monotone {State : Type u} (ts : TransitionSystem State) :
    Monotone (postOp ts) := by
  intro P Q hPQ s' hPost
  cases hPost with
  | inl hI => exact Or.inl hI
  | inr hStep =>
    rcases hStep with ⟨s, hPs, hT⟩
    exact Or.inr ⟨s, hPQ s hPs, hT⟩

/-- Clauses (1) and (2) of a CHC solution are equivalent to `Inv` being a pre-fixed point of `postOp ts`. -/
theorem chc_clauses_iff_prefixed
    {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop) :
    ((∀ s, ts.Init s → Inv s) ∧ (∀ s s', Inv s → ts.Trans s s' → Inv s')) ↔
      IsPreFixedPoint (postOp ts) Inv := by
  constructor
  · intro ⟨hInit, hTrans⟩ s' hPost
    cases hPost with
    | inl hI => exact hInit s' hI
    | inr hStep =>
      rcases hStep with ⟨s, hInv, hT⟩
      exact hTrans s s' hInv hT
  · intro hPre
    constructor
    · intro s hI
      exact hPre s (Or.inl hI)
    · intro s s' hInv hT
      exact hPre s' (Or.inr ⟨s, hInv, hT⟩)

/-- Exact Knaster-Tarski characterization: `Reach ts` coincides with `lfp (postOp ts)`. -/
theorem reach_iff_lfp_postOp
    {State : Type u} (ts : TransitionSystem State) :
    ∀ s, Reach ts s ↔ lfp (postOp ts) s := by
  intro s
  constructor
  · intro hReach P hPre
    have hClauses := (chc_clauses_iff_prefixed ts P).mpr hPre
    exact reach_implies_inv ts P hClauses.1 hClauses.2 s hReach
  · intro hLfp
    apply hLfp (Reach ts)
    intro s' hPost
    cases hPost with
    | inl hI => exact Reach.init hI
    | inr hStep =>
      rcases hStep with ⟨s0, hR0, hT⟩
      exact Reach.step hR0 hT

/-- Soundness of CHC invariants derived directly via Knaster-Tarski `lfp` leastness. -/
theorem chc_sound_via_knaster_tarski
    {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hPre : IsPreFixedPoint (postOp ts) Inv)
    (hSafe : ∀ s, Inv s → ¬ ts.Bad s) :
    ∀ s, Reach ts s → ¬ ts.Bad s := by
  intro s hReach
  have hLfp : lfp (postOp ts) s := (reach_iff_lfp_postOp ts s).mp hReach
  have hInv : Inv s := knaster_tarski_lfp_least (postOp ts) Inv hPre s hLfp
  exact hSafe s hInv

/-- **Semantic Completeness of CHC**: If no reachable state is `Bad`, then there exists
    a valid CHC solution (namely `Reach ts` itself). -/
theorem chc_complete
    {State : Type u} (ts : TransitionSystem State)
    (hSafe : ∀ s, Reach ts s → ¬ ts.Bad s) :
    Nonempty (ChcSolution ts) :=
  ⟨{ Inv   := Reach ts
     init  := fun _ hI => Reach.init hI
     trans := fun _ _ hR hT => Reach.step hR hT
     safe  := hSafe }⟩

/-- **Spacer / IC3 Frame-Convergence Soundness**:
    Given a monotone over-approximating frame trace `F : Nat → State → Prop` where
    `Init ⊆ F 0`, `F k ⊆ F (k + 1)`, `Trans(F k) ⊆ F (k + 1)`, if at some level `k`
    the frame converges (`F (k + 1) ⊆ F k`) and excludes `Bad`, then `F k` is an
    inductive CHC invariant and the transition system is safe. -/
theorem spacer_frame_inductive_sound
    {State : Type u} (ts : TransitionSystem State) (F : Nat → State → Prop)
    (hInit0 : ∀ s, ts.Init s → F 0 s)
    (hMono  : ∀ k s, F k s → F (k + 1) s)
    (hStep  : ∀ k s s', F k s → ts.Trans s s' → F (k + 1) s')
    (k : Nat)
    (hConv  : ∀ s, F (k + 1) s → F k s)
    (hSafeK : ∀ s, F k s → ¬ ts.Bad s) :
    ∀ s, Reach ts s → ¬ ts.Bad s := by
  have hInitK : ∀ m s, ts.Init s → F m s := by
    intro m
    induction m with
    | zero => exact hInit0
    | succ m ih => exact fun s hI => hMono m s (ih s hI)
  exact chc_inductive_invariant_sound ts (F k)
    (hInitK k)
    (fun s s' hFk hT => hConv s' (hStep k s s' hFk hT))
    hSafeK


/-! ============================================================================
SECTION 3: Compositional Assume-Guarantee Circular Induction
============================================================================ -/

/-- **Compositional Assume-Guarantee Circular Induction Theorem**:
    Two interacting components produce traces `trA, trB : Nat → Val` with safety
    predicates `PA, PB : Val → Prop`.
    - Component A guarantees `PA (trA n)` assuming `PB (trB k)` for all `k < n`.
    - Component B guarantees `PB (trB n)` assuming `PA (trA k)` for all `k < n`.
    Strong induction on step index `n` breaks the apparent circularity `A ▷ B` and `B ▷ A`,
    establishing `∀ n, PA (trA n) ∧ PB (trB n)`. -/
theorem assume_guarantee_circular_sound
    {Val : Type u}
    (trA trB : Nat → Val)
    (PA PB : Val → Prop)
    (hA : ∀ n, (∀ k, k < n → PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k < n → PA (trA k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih
  have hPA : PA (trA m) := hA m (fun k hk => (ih k hk).2)
  have hPB : PB (trB m) := hB m (fun k hk => (ih k hk).1)
  exact ⟨hPA, hPB⟩

/-- **McMillan-Style Asymmetric Assume-Guarantee Theorem**:
    Component A assumes `PB` strictly prior (`k < n`), while Component B may assume
    `PA` up to and including the current step (`k ≤ n`). Still well-founded because
    `PA (trA n)` is established first from `< n`, then fed into `B` at step `n`. -/
theorem assume_guarantee_asymmetric_sound
    {Val : Type u}
    (trA trB : Nat → Val)
    (PA PB : Val → Prop)
    (hA : ∀ n, (∀ k, k < n → PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k ≤ n → PA (trA k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih
  have hPA : PA (trA m) := hA m (fun k hk => (ih k hk).2)
  have hPA_le : ∀ k, k ≤ m → PA (trA k) := by
    intro k hk
    cases Nat.eq_or_lt_of_le hk with
    | inl hEq => rw [hEq]; exact hPA
    | inr hLt => exact (ih k hLt).1
  have hPB : PB (trB m) := hB m hPA_le
  exact ⟨hPA, hPB⟩

/-- **Stateful Mutual Assume-Guarantee Theorem**:
    Each component may rely on BOTH its own past safety and the peer's past safety
    for all steps `k < n`. -/
theorem assume_guarantee_stateful_sound
    {ValA : Type u} {ValB : Type v}
    (trA : Nat → ValA) (trB : Nat → ValB)
    (PA : ValA → Prop) (PB : ValB → Prop)
    (hA : ∀ n, (∀ k, k < n → PA (trA k) ∧ PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k < n → PA (trA k) ∧ PB (trB k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih
  exact ⟨hA m ih, hB m ih⟩

/-- **N-Component Circular Assume-Guarantee Theorem**:
    Generalizes binary circular assume-guarantee to any indexed family `I` of components:
    each component `i` guarantees `P i (tr i n)` assuming all components `j` satisfy
    `P j (tr j k)` for all `k < n`. -/
theorem assume_guarantee_n_component_sound
    {I : Type u} {Val : Type v}
    (tr : I → Nat → Val)
    (P : I → Val → Prop)
    (hComp : ∀ i n, (∀ j k, k < n → P j (tr j k)) → P i (tr i n)) :
    ∀ n i, P i (tr i n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => ∀ i, P i (tr i m)) n ?_
  intro m ih i
  exact hComp i m (fun j k hk => ih k hk j)


/-! ============================================================================
SECTION 4: Concrete Instantiated Verification Examples
============================================================================ -/

/-- Example 1: Even-counter transition system verified via `chc_inductive_invariant_sound`.
    Starts at `0`, increments by `2`, and `Bad s := s % 2 = 1` (odd states). -/
def evenCounterTS : TransitionSystem Nat where
  Init  := fun s => s = 0
  Trans := fun s s' => s' = s + 2
  Bad   := fun s => s % 2 = 1

theorem evenCounter_safe : ∀ s, Reach evenCounterTS s → ¬ evenCounterTS.Bad s := by
  apply chc_inductive_invariant_sound evenCounterTS (fun s => s % 2 = 0)
  · intro s hI
    subst hI
    rfl
  · intro s s' hInv hT
    subst hT
    rw [Nat.add_mod_right]
    exact hInv
  · intro s hInv hBad
    change s % 2 = 1 at hBad
    rw [hInv] at hBad
    exact Nat.noConfusion hBad

/- Example 2: Coupled alternating traces `(coupledA, coupledB)` verified via
   `assume_guarantee_circular_sound`.
   `coupledA 0 = 0`, `coupledB 0 = 1`,
   `coupledA (n+1) = coupledB n + 1`, `coupledB (n+1) = coupledA n + 1`.
   Invariant: `coupledA n` is always even and `coupledB n` is always odd. -/
mutual
  /-- Trace of component A, always producing even values. -/
  def coupledA : Nat → Nat
    | 0     => 0
    | n + 1 => coupledB n + 1

  /-- Trace of component B, always producing odd values. -/
  def coupledB : Nat → Nat
    | 0     => 1
    | n + 1 => coupledA n + 1
end

theorem coupled_parity_safe : ∀ n, coupledA n % 2 = 0 ∧ coupledB n % 2 = 1 := by
  apply assume_guarantee_circular_sound coupledA coupledB (fun v => v % 2 = 0) (fun v => v % 2 = 1)
  · intro n hB
    cases n with
    | zero => rfl
    | succ k =>
      have hk : coupledB k % 2 = 1 := hB k (Nat.lt_succ_self k)
      change (coupledB k + 1) % 2 = 0
      rw [Nat.add_mod, hk]
  · intro n hA
    cases n with
    | zero => rfl
    | succ k =>
      have hk : coupledA k % 2 = 0 := hA k (Nat.lt_succ_self k)
      change (coupledA k + 1) % 2 = 1
      rw [Nat.add_mod, hk]

end Gift40

/-! ============================================================================
SECTION 5: Axiom Audit (`#print axioms`)
============================================================================ -/

#print axioms Gift40.knaster_tarski_lfp_least
#print axioms Gift40.knaster_tarski_lfp_fixedpoint_iff
#print axioms Gift40.knaster_tarski_lfp_fixedpoint
#print axioms Gift40.knaster_tarski_gfp_greatest
#print axioms Gift40.knaster_tarski_gfp_fixedpoint_iff
#print axioms Gift40.knaster_tarski_gfp_fixedpoint
#print axioms Gift40.chc_inductive_invariant_sound
#print axioms Gift40.chc_solution_sound
#print axioms Gift40.reach_iff_lfp_postOp
#print axioms Gift40.chc_sound_via_knaster_tarski
#print axioms Gift40.chc_complete
#print axioms Gift40.spacer_frame_inductive_sound
#print axioms Gift40.assume_guarantee_circular_sound
#print axioms Gift40.assume_guarantee_asymmetric_sound
#print axioms Gift40.assume_guarantee_stateful_sound
#print axioms Gift40.assume_guarantee_n_component_sound
#print axioms Gift40.evenCounter_safe
#print axioms Gift40.coupled_parity_safe
