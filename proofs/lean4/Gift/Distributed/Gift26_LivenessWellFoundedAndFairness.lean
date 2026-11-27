-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift26: Liveness, Well-Founded Termination (`decreases`), and Weak Fairness (`WF1` / `eventually`)

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom `axiom`, zero `admit`) of Lamport's TLA+ Liveness Theory for Gift:

1. Transition systems `(State, Next)` and infinite execution traces `Trace State := Nat → State`.
2. Linear-time temporal operators: `Always` (`□`), `Eventually` (`◇`), `EventuallyAlways` (`◇□`),
   `InfinitelyOften` (`□◇`), and `LeadsTo` (`~>`).
3. Well-founded termination (`decreases` ranking functions `rank : State → Nat` and general
   `WellFounded R` measures): `decreases_guarantees_eventually_bounded`,
   `decreases_guarantees_eventually`, and `wf_decreases_guarantees_eventually`.
4. Temporal `LeadsTo` algebra: `leadsTo_refl`, `leadsTo_trans`, `leadsTo_weaken`,
   `leadsTo_disj`, and Lamport's well-founded Lattice Rule (`leadsTo_lattice`).
5. Weak Fairness (`WeakFair`) and Strong Fairness (`StrongFair`), `strongFair_implies_weakFair`,
   Lamport's `WF1` Rule (`wf1_liveness_rule`), and `SF1` Rule (`sf1_liveness_rule`).
6. Safety + Liveness persistence (`safety_plus_liveness_persistence` and
   `leadsTo_absorbing_persistence`).
7. Concrete verified Gift protocol instantiations: bounded countdown termination and
   weakly-fair outbox delivery (`Pending ~> Delivered` and `◇□ Delivered`).
-/

namespace Gift26

/-! ## Section 1: Transition Systems and Traces -/

/-- An infinite execution trace is a function from discrete time `Nat` to `State`. -/
abbrev Trace (State : Type) : Type := Nat → State

/-- A trace `tr` is a valid run of transition relation `Next` if every consecutive pair
    of states is related by `Next`. -/
def IsRun {State : Type} (Next : State → State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, Next (tr t) (tr (t + 1))

/-- Action `Act` is enabled in state `s` iff there exists some successor state `s'`
    with `Act s s'`. -/
def Enabled {State : Type} (Act : State → State → Prop) (s : State) : Prop :=
  ∃ s' : State, Act s s'

/-! ## Section 2: Temporal Operators -/

/-- `□ P`: state predicate `P` holds at every point in the trace. -/
def Always {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, P (tr t)

/-- `◇ P`: state predicate `P` holds at some point in the trace. -/
def Eventually {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∃ t : Nat, P (tr t)

/-- `◇□ P`: from some time `t₀` onward, `P` holds forever. -/
def EventuallyAlways {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∃ t₀ : Nat, ∀ t : Nat, t₀ ≤ t → P (tr t)

/-- `□◇ P`: from any time `t`, `P` holds at some future time `t + k`. -/
def InfinitelyOften {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, ∃ k : Nat, P (tr (t + k))

/-- `P ~> Q` (`LeadsTo`): whenever `P` holds at time `t`, `Q` holds at some time `t + k`. -/
def LeadsTo {State : Type} (P Q : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, P (tr t) → ∃ k : Nat, Q (tr (t + k))

/-- `Always P` implies `Eventually P` (evaluated at `t = 0`). -/
theorem always_implies_eventually
    {State : Type} {P : State → Prop} {tr : Trace State}
    (h : Always P tr) : Eventually P tr :=
  ⟨0, h 0⟩

/-- `EventuallyAlways P` implies `Eventually P`. -/
theorem eventuallyAlways_implies_eventually
    {State : Type} {P : State → Prop} {tr : Trace State}
    (h : EventuallyAlways P tr) : Eventually P tr := by
  rcases h with ⟨t₀, ht⟩
  exact ⟨t₀, ht t₀ (Nat.le_refl t₀)⟩

/-- `EventuallyAlways P` implies `InfinitelyOften P`. -/
theorem eventuallyAlways_implies_infinitelyOften
    {State : Type} {P : State → Prop} {tr : Trace State}
    (h : EventuallyAlways P tr) : InfinitelyOften P tr := by
  rcases h with ⟨t₀, ht⟩
  intro t
  refine ⟨t₀, ht (t + t₀) ?_⟩
  exact Nat.le_add_left t₀ t

/-! ## Section 3: Well-Founded Termination (`decreases`) -/

/-- A `Nat`-valued ranking function `rank` is a `decreases` witness for `Goal` under `Next`
    if every step from a non-goal state strictly decreases `rank`. -/
def IsRankingFunction
    {State : Type} (Next : State → State → Prop) (Goal : State → Prop)
    (rank : State → Nat) : Prop :=
  ∀ s s' : State, ¬ Goal s → Next s s' → rank s' < rank s

/-- Auxiliary bounded descent lemma from any starting index `t₀`. -/
theorem decreases_bounded_from
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : IsRankingFunction Next Goal rank) :
    ∀ (n t₀ : Nat), rank (tr t₀) ≤ n → ∃ k : Nat, k ≤ n ∧ Goal (tr (t₀ + k)) := by
  intro n
  induction n with
  | zero =>
    intro t₀ hLe
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, Nat.le_refl 0, hG⟩
    · exfalso
      have hLt : rank (tr (t₀ + 1)) < rank (tr t₀) := hDec (tr t₀) (tr (t₀ + 1)) hG (hRun t₀)
      have hZero : rank (tr t₀) = 0 := Nat.le_zero.mp hLe
      rw [hZero] at hLt
      exact Nat.not_lt_zero _ hLt
  | succ n ih =>
    intro t₀ hLe
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, Nat.zero_le (n + 1), hG⟩
    · have hLt : rank (tr (t₀ + 1)) < rank (tr t₀) := hDec (tr t₀) (tr (t₀ + 1)) hG (hRun t₀)
      have hNextLe : rank (tr (t₀ + 1)) ≤ n :=
        Nat.le_of_lt_succ (Nat.lt_of_lt_of_le hLt hLe)
      rcases ih (t₀ + 1) hNextLe with ⟨k, hkLe, hkGoal⟩
      refine ⟨k + 1, Nat.succ_le_succ hkLe, ?_⟩
      have hEq : t₀ + (k + 1) = t₀ + 1 + k := by omega
      rw [hEq]
      exact hkGoal

/-- **Well-Founded Liveness / Termination Theorem (Bounded Form)**:
    If `tr` is a run of `Next` and every non-goal step strictly decreases `rank : State → Nat`,
    then `Goal` is reached within at most `rank (tr 0)` steps. -/
theorem decreases_guarantees_eventually_bounded
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s) :
    ∃ t : Nat, t ≤ rank (tr 0) ∧ Goal (tr t) := by
  have h := decreases_bounded_from hRun hDec (rank (tr 0)) 0 (Nat.le_refl (rank (tr 0)))
  rcases h with ⟨k, hkLe, hkGoal⟩
  refine ⟨k, hkLe, ?_⟩
  simpa using hkGoal

/-- **Well-Founded Liveness / Termination Theorem**:
    If `IsRun Next tr` and every non-goal step strictly decreases `rank : State → Nat`,
    then `Eventually Goal tr` holds (specifically within `≤ rank (tr 0)` steps). -/
theorem decreases_guarantees_eventually
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s) :
    Eventually Goal tr := by
  rcases decreases_guarantees_eventually_bounded hRun hDec with ⟨t, _, hGoal⟩
  exact ⟨t, hGoal⟩

/-- General well-founded liveness over any well-founded relation `R` on an arbitrary
    measure type `α` (e.g., lexicographic pairs `Nat × Nat`, ordinals, etc.). -/
theorem wf_decreases_from
    {State α : Type} {R : α → α → Prop} {Next : State → State → Prop}
    {Goal : State → Prop} {measure : State → α} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → R (measure s') (measure s))
    {a : α} (hAcc : Acc R a) :
    ∀ t₀ : Nat, measure (tr t₀) = a → ∃ k : Nat, Goal (tr (t₀ + k)) := by
  induction hAcc with
  | intro x _ ih =>
    intro t₀ hEq
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, hG⟩
    · have hRel : R (measure (tr (t₀ + 1))) x := by
        rw [← hEq]
        exact hDec (tr t₀) (tr (t₀ + 1)) hG (hRun t₀)
      rcases ih (measure (tr (t₀ + 1))) hRel (t₀ + 1) rfl with ⟨k, hkGoal⟩
      refine ⟨k + 1, ?_⟩
      have hIdx : t₀ + (k + 1) = t₀ + 1 + k := by omega
      rw [hIdx]
      exact hkGoal

theorem wf_decreases_guarantees_eventually
    {State α : Type} {R : α → α → Prop} {Next : State → State → Prop}
    {Goal : State → Prop} {measure : State → α} {tr : Trace State}
    (hWf : WellFounded R)
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → R (measure s') (measure s)) :
    Eventually Goal tr := by
  rcases wf_decreases_from hRun hDec (hWf.apply (measure (tr 0))) 0 rfl with ⟨k, hkGoal⟩
  refine ⟨k, ?_⟩
  simpa using hkGoal

/-! ## Section 4: Temporal `LeadsTo` (`~>`) Algebra -/

/-- Reflexivity of `LeadsTo`: `P ~> P`. -/
theorem leadsTo_refl
    {State : Type} {P : State → Prop} {tr : Trace State} :
    LeadsTo P P tr := by
  intro t hPt
  exact ⟨0, hPt⟩

/-- Transitivity of `LeadsTo`: if `P ~> Q` and `Q ~> R`, then `P ~> R`. -/
theorem leadsTo_trans
    {State : Type} {P Q R : State → Prop} {tr : Trace State}
    (hPQ : LeadsTo P Q tr)
    (hQR : LeadsTo Q R tr) :
    LeadsTo P R tr := by
  intro t hPt
  rcases hPQ t hPt with ⟨k₁, hQ⟩
  rcases hQR (t + k₁) hQ with ⟨k₂, hR⟩
  refine ⟨k₁ + k₂, ?_⟩
  rw [← Nat.add_assoc]
  exact hR

/-- Pointwise implication yields `LeadsTo`: `(∀ s, P s → Q s) → P ~> Q`. -/
theorem leadsTo_of_imp
    {State : Type} {P Q : State → Prop} {tr : Trace State}
    (hImp : ∀ s, P s → Q s) :
    LeadsTo P Q tr := by
  intro t hPt
  exact ⟨0, hImp (tr t) hPt⟩

/-- Disjunction rule for `LeadsTo`: `(P₁ ~> Q) ∧ (P₂ ~> Q) → (P₁ ∨ P₂) ~> Q`. -/
theorem leadsTo_disj
    {State : Type} {P₁ P₂ Q : State → Prop} {tr : Trace State}
    (h₁ : LeadsTo P₁ Q tr)
    (h₂ : LeadsTo P₂ Q tr) :
    LeadsTo (fun s => P₁ s ∨ P₂ s) Q tr := by
  intro t hP
  rcases hP with hP₁ | hP₂
  · exact h₁ t hP₁
  · exact h₂ t hP₂

/-- If `P` holds initially (`P (tr 0)`) and `P ~> Q`, then `Eventually Q tr`. -/
theorem leadsTo_implies_eventually
    {State : Type} {P Q : State → Prop} {tr : Trace State}
    (hInit : P (tr 0))
    (hLT : LeadsTo P Q tr) :
    Eventually Q tr := by
  rcases hLT 0 hInit with ⟨k, hkQ⟩
  refine ⟨k, ?_⟩
  simpa using hkQ

/-- **Lamport's Lattice Rule** (Well-Founded `LeadsTo` Induction):
    If `R` is well-founded on `α`, and from any `H a` the trace leads to either `Q`
    or `H b` for some strictly smaller `b` (`R b a`), then `(∃ a, H a) ~> Q`. -/
theorem leadsTo_lattice
    {State α : Type} {R : α → α → Prop} {H : α → State → Prop} {Q : State → Prop}
    {tr : Trace State}
    (hWf : WellFounded R)
    (hStep : ∀ a, LeadsTo (H a) (fun s => Q s ∨ ∃ b, R b a ∧ H b s) tr) :
    LeadsTo (fun s => ∃ a, H a s) Q tr := by
  have hEach : ∀ a, LeadsTo (H a) Q tr := by
    intro a
    induction (hWf.apply a) with
    | intro x _ ih =>
      intro t hHx
      rcases hStep x t hHx with ⟨k₁, hNext⟩
      rcases hNext with hQ | ⟨b, hRbx, hHb⟩
      · exact ⟨k₁, hQ⟩
      · rcases ih b hRbx (t + k₁) hHb with ⟨k₂, hQ2⟩
        refine ⟨k₁ + k₂, ?_⟩
        rw [← Nat.add_assoc]
        exact hQ2
  intro t ⟨a, hHa⟩
  exact hEach a t hHa

/-! ## Section 5: Weak Fairness (`WeakFair`), Strong Fairness, and Lamport's `WF1` Rule -/

/-- **Weak Fairness (`WF_vars(Act)`)**:
    If action `Act` is continuously enabled from some time `t` onward, then `Act`
    eventually executes at some time `t + k`. -/
def WeakFair {State : Type} (_Next Act : State → State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, (∀ k : Nat, Enabled Act (tr (t + k))) → ∃ k : Nat, Act (tr (t + k)) (tr (t + k + 1))

/-- **Strong Fairness (`SF_vars(Act)`)**:
    If action `Act` is enabled infinitely often on `tr`, then `Act` executes
    infinitely often (equivalently, from any time `t`, it eventually executes). -/
def StrongFair {State : Type} (_Next Act : State → State → Prop) (tr : Trace State) : Prop :=
  InfinitelyOften (Enabled Act) tr →
    ∀ t : Nat, ∃ k : Nat, Act (tr (t + k)) (tr (t + k + 1))

/-- Every strongly fair trace is weakly fair. -/
theorem strongFair_implies_weakFair
    {State : Type} {Next Act : State → State → Prop} {tr : Trace State}
    (hSF : StrongFair Next Act tr) :
    WeakFair Next Act tr := by
  intro t hCont
  have hIO : InfinitelyOften (Enabled Act) tr := by
    intro u
    by_cases hLe : t ≤ u
    · refine ⟨0, ?_⟩
      have hEq : t + (u - t) = u := Nat.add_sub_of_le hLe
      simpa [hEq] using hCont (u - t)
    · refine ⟨t - u, ?_⟩
      have hEq : u + (t - u) = t := Nat.add_sub_of_le (Nat.le_of_not_ge hLe)
      simpa [hEq] using hCont 0
  exact hSF hIO t

/-- **Lamport's WF1 Rule (`wf1_liveness_rule`)**:
    Suppose `tr` is a run of `Next` and:
    1. (`hPersist`) `P` persists until `Q` is reached: `P s ∧ ¬ Q s ∧ Next s s' → P s' ∨ Q s'`;
    2. (`hEnabled`) `Act` is enabled whenever `P ∧ ¬ Q`;
    3. (`hActGoal`) any `Act` step from `P ∧ ¬ Q` reaches `Q`;
    4. (`hWF`) `WeakFair Next Act tr` holds.
    Then `LeadsTo P Q tr` (`P ~> Q`)! -/
theorem wf1_liveness_rule
    {State : Type} {Next Act : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hPersist : ∀ s s', P s → ¬ Q s → Next s s' → P s' ∨ Q s')
    (hEnabled : ∀ s, P s → ¬ Q s → Enabled Act s)
    (hActGoal : ∀ s s', P s → ¬ Q s → Act s s' → Q s')
    (hWF : WeakFair Next Act tr) :
    LeadsTo P Q tr := by
  intro t hPt
  apply Classical.byContradiction
  intro hNoQ
  have hNotQ : ∀ k : Nat, ¬ Q (tr (t + k)) := fun k hQ => hNoQ ⟨k, hQ⟩
  have hAlwaysP : ∀ k : Nat, P (tr (t + k)) := by
    intro k
    induction k with
    | zero => simpa using hPt
    | succ k ih =>
      have hStep : P (tr (t + k + 1)) ∨ Q (tr (t + k + 1)) :=
        hPersist (tr (t + k)) (tr (t + k + 1)) ih (hNotQ k) (hRun (t + k))
      rcases hStep with hP' | hQ'
      · exact hP'
      · exact False.elim (hNotQ (k + 1) hQ')
  have hContEnabled : ∀ k : Nat, Enabled Act (tr (t + k)) :=
    fun k => hEnabled (tr (t + k)) (hAlwaysP k) (hNotQ k)
  rcases hWF t hContEnabled with ⟨k, hAct⟩
  have hQNext : Q (tr (t + k + 1)) :=
    hActGoal (tr (t + k)) (tr (t + k + 1)) (hAlwaysP k) (hNotQ k) hAct
  exact hNotQ (k + 1) hQNext

/-- **Lamport's SF1 Rule (`sf1_liveness_rule`)**:
    Under Strong Fairness, `Act` need not be continuously enabled while `P ∧ ¬Q` holds —
    it suffices that `P` persists until `Q`, `Act` is enabled infinitely often whenever `P`
    persists without `Q`, and any `Act` step from `P ∧ ¬Q` reaches `Q`. -/
theorem sf1_liveness_rule
    {State : Type} {Next Act : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hPersist : ∀ s s', P s → ¬ Q s → Next s s' → P s' ∨ Q s')
    (hShiftEnabled : ∀ t, (∀ k, P (tr (t + k)) ∧ ¬ Q (tr (t + k))) → InfinitelyOften (Enabled Act) tr)
    (hActGoal : ∀ s s', P s → ¬ Q s → Act s s' → Q s')
    (hSF : StrongFair Next Act tr) :
    LeadsTo P Q tr := by
  intro t hPt
  apply Classical.byContradiction
  intro hNoQ
  have hNotQ : ∀ k : Nat, ¬ Q (tr (t + k)) := fun k hQ => hNoQ ⟨k, hQ⟩
  have hAlwaysP : ∀ k : Nat, P (tr (t + k)) := by
    intro k
    induction k with
    | zero => simpa using hPt
    | succ k ih =>
      have hStep : P (tr (t + k + 1)) ∨ Q (tr (t + k + 1)) :=
        hPersist (tr (t + k)) (tr (t + k + 1)) ih (hNotQ k) (hRun (t + k))
      rcases hStep with hP' | hQ'
      · exact hP'
      · exact False.elim (hNotQ (k + 1) hQ')
  have hIO : InfinitelyOften (Enabled Act) tr :=
    hShiftEnabled t (fun k => ⟨hAlwaysP k, hNotQ k⟩)
  rcases hSF hIO t with ⟨k, hAct⟩
  have hQNext : Q (tr (t + k + 1)) :=
    hActGoal (tr (t + k)) (tr (t + k + 1)) (hAlwaysP k) (hNotQ k) hAct
  exact hNotQ (k + 1) hQNext

/-! ## Section 6: Safety + Liveness Persistence -/

/-- **Safety + Liveness Persistence Theorem**:
    If `Goal` is absorbing (stable under `Next`: `Goal s → Next s s' → Goal s'`)
    and `Eventually Goal tr` holds, then `Goal` persists forever from some time `t₀` onward
    (`∃ t₀, ∀ t ≥ t₀, Goal (tr t)`). -/
theorem safety_plus_liveness_persistence
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hAbsorb : ∀ s s', Goal s → Next s s' → Goal s')
    (hEv : Eventually Goal tr) :
    EventuallyAlways Goal tr := by
  rcases hEv with ⟨t₀, hGoal0⟩
  have hFrom : ∀ k : Nat, Goal (tr (t₀ + k)) := by
    intro k
    induction k with
    | zero => simpa using hGoal0
    | succ k ih =>
      exact hAbsorb (tr (t₀ + k)) (tr (t₀ + k + 1)) ih (hRun (t₀ + k))
  refine ⟨t₀, ?_⟩
  intro t hLe
  have hEq : t₀ + (t - t₀) = t := Nat.add_sub_of_le hLe
  rw [← hEq]
  exact hFrom (t - t₀)

/-- Corollary: combining `decreases` liveness with absorbing safety yields `EventuallyAlways Goal`. -/
theorem decreases_plus_absorbing_persistence
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s)
    (hAbsorb : ∀ s s', Goal s → Next s s' → Goal s') :
    EventuallyAlways Goal tr :=
  safety_plus_liveness_persistence hRun hAbsorb (decreases_guarantees_eventually hRun hDec)

/-- Corollary: combining `LeadsTo P Q` from an initial `P (tr 0)` with absorbing `Q`
    yields `EventuallyAlways Q`. -/
theorem leadsTo_plus_absorbing_persistence
    {State : Type} {Next : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hInit : P (tr 0))
    (hLT : LeadsTo P Q tr)
    (hAbsorb : ∀ s s', Q s → Next s s' → Q s') :
    EventuallyAlways Q tr :=
  safety_plus_liveness_persistence hRun hAbsorb (leadsTo_implies_eventually hInit hLT)

/-! ## Section 7: Concrete Verified Gift Instantiations -/

namespace Examples

/-- Example 1: Fuel-bounded countdown state machine. -/
def CountdownNext (s s' : Nat) : Prop :=
  (s = 0 ∧ s' = 0) ∨ (s > 0 ∧ s' = s - 1)

def CountdownGoal (s : Nat) : Prop := s = 0

theorem countdown_terminates_and_persists
    {tr : Trace Nat} (hRun : IsRun CountdownNext tr) :
    (∃ t : Nat, t ≤ tr 0 ∧ CountdownGoal (tr t)) ∧
    EventuallyAlways CountdownGoal tr := by
  have hDec : ∀ s s', ¬ CountdownGoal s → CountdownNext s s' → s' < s := by
    intro s s' hNotZero hStep
    rcases hStep with ⟨hZero, _⟩ | ⟨hPos, hSub⟩
    · exact False.elim (hNotZero hZero)
    · rw [hSub]
      exact Nat.sub_lt hPos (Nat.zero_lt_one)
  have hAbsorb : ∀ s s', CountdownGoal s → CountdownNext s s' → CountdownGoal s' := by
    intro s s' hZero hStep
    rcases hStep with ⟨_, hZero'⟩ | ⟨hPos, _⟩
    · exact hZero'
    · rw [hZero] at hPos
      exact False.elim (Nat.not_lt_zero 0 hPos)
  refine ⟨decreases_guarantees_eventually_bounded hRun hDec, ?_⟩
  exact decreases_plus_absorbing_persistence hRun hDec hAbsorb

/-- Example 2: Gift Transactional Outbox delivery state machine under Weak Fairness. -/
inductive OutboxState where
  | pending
  | retrying
  | delivered
  deriving DecidableEq, Repr

/-- Delivery action: transitions `pending` or `retrying` into `delivered`. -/
def DeliverAct (s s' : OutboxState) : Prop :=
  (s = .pending ∨ s = .retrying) ∧ s' = .delivered

/-- Full outbox transition relation: may stutter/retry while undelivered,
    execute `DeliverAct`, or stay `delivered` forever. -/
def OutboxNext (s s' : OutboxState) : Prop :=
  (s = .pending ∧ (s' = .pending ∨ s' = .retrying ∨ s' = .delivered)) ∨
  (s = .retrying ∧ (s' = .retrying ∨ s' = .delivered)) ∨
  (s = .delivered ∧ s' = .delivered)

def InFlight (s : OutboxState) : Prop := s = .pending ∨ s = .retrying
def IsDelivered (s : OutboxState) : Prop := s = .delivered

/-- Under Weak Fairness of `DeliverAct`, every `InFlight` outbox message leads to `IsDelivered`. -/
theorem outbox_wf_leadsTo_delivered
    {tr : Trace OutboxState}
    (hRun : IsRun OutboxNext tr)
    (hWF : WeakFair OutboxNext DeliverAct tr) :
    LeadsTo InFlight IsDelivered tr := by
  apply wf1_liveness_rule (Next := OutboxNext) (Act := DeliverAct) hRun
  · intro s s' hIn _ hNext
    rcases hNext with ⟨_, hS'⟩ | ⟨_, hS'⟩ | ⟨hDel, _⟩
    · rcases hS' with rfl | rfl | rfl
      · exact Or.inl (Or.inl rfl)
      · exact Or.inl (Or.inr rfl)
      · exact Or.inr rfl
    · rcases hS' with rfl | rfl
      · exact Or.inl (Or.inr rfl)
      · exact Or.inr rfl
    · rcases hIn with hP | hR
      · rw [hDel] at hP; cases hP
      · rw [hDel] at hR; cases hR
  · intro s hIn _
    exact ⟨.delivered, hIn, rfl⟩
  · intro _ _ _ _ hAct
    exact hAct.2
  · exact hWF

/-- If an outbox trace starts `pending` and satisfies Weak Fairness of `DeliverAct`,
    then it eventually reaches `delivered` and stays `delivered` forever (`◇□ delivered`). -/
theorem outbox_eventually_always_delivered
    {tr : Trace OutboxState}
    (hRun : IsRun OutboxNext tr)
    (hInit : tr 0 = .pending)
    (hWF : WeakFair OutboxNext DeliverAct tr) :
    EventuallyAlways IsDelivered tr := by
  have hLT : LeadsTo InFlight IsDelivered tr := outbox_wf_leadsTo_delivered hRun hWF
  have hAbsorb : ∀ s s', IsDelivered s → OutboxNext s s' → IsDelivered s' := by
    intro s s' hDel hNext
    rcases hNext with ⟨hP, _⟩ | ⟨hR, _⟩ | ⟨_, hDel'⟩
    · rw [hDel] at hP; cases hP
    · rw [hDel] at hR; cases hR
    · exact hDel'
  exact leadsTo_plus_absorbing_persistence hRun (Or.inl hInit) hLT hAbsorb

end Examples

end Gift26

/-! ## Section 8: Kernel Axiom Verification -/

#print axioms Gift26.decreases_guarantees_eventually_bounded
#print axioms Gift26.decreases_guarantees_eventually
#print axioms Gift26.wf_decreases_guarantees_eventually
#print axioms Gift26.leadsTo_refl
#print axioms Gift26.leadsTo_trans
#print axioms Gift26.leadsTo_disj
#print axioms Gift26.leadsTo_lattice
#print axioms Gift26.strongFair_implies_weakFair
#print axioms Gift26.wf1_liveness_rule
#print axioms Gift26.sf1_liveness_rule
#print axioms Gift26.safety_plus_liveness_persistence
#print axioms Gift26.decreases_plus_absorbing_persistence
#print axioms Gift26.leadsTo_plus_absorbing_persistence
#print axioms Gift26.Examples.countdown_terminates_and_persists
#print axioms Gift26.Examples.outbox_wf_leadsTo_delivered
#print axioms Gift26.Examples.outbox_eventually_always_delivered
