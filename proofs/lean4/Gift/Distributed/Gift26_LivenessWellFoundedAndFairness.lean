-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift26: Liveness, Well-Founded Termination (`decreases`), `LeadsTo`,
    and Weak/Strong Fairness (`WF1`/`SF1`) -/

namespace Gift26

/-! ## Section 1: Transition Systems and Traces -/

abbrev Trace (State : Type) : Type := Nat → State

def IsRun {State : Type} (Next : State → State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, Next (tr t) (tr (t + 1))

def Enabled {State : Type} (Act : State → State → Prop) (s : State) : Prop :=
  ∃ s' : State, Act s s'

/-! ## Section 2: Temporal Operators -/

def Always {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, P (tr t)

def Eventually {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∃ t : Nat, P (tr t)

def EventuallyAlways {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∃ t₀ : Nat, ∀ t : Nat, t₀ ≤ t → P (tr t)

def InfinitelyOften {State : Type} (P : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, ∃ k : Nat, P (tr (t + k))

def LeadsTo {State : Type} (P Q : State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, P (tr t) → ∃ k : Nat, Q (tr (t + k))

/-! ## Section 3: Well-Founded Termination (`decreases`) -/

def IsRankingFunction
    {State : Type} (Next : State → State → Prop) (Goal : State → Prop)
    (rank : State → Nat) : Prop :=
  ∀ s s' : State, ¬ Goal s → Next s s' → rank s' < rank s

theorem decreases_bounded_from
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : IsRankingFunction Next Goal rank) :
    ∀ (n t₀ : Nat), rank (tr t₀) ≤ n → ∃ k : Nat, k ≤ n ∧ Goal (tr (t₀ + k)) := by
  intro n; induction n with
  | zero =>
    intro t₀ hLe
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, Nat.le_refl 0, hG⟩
    · have := hDec (tr t₀) (tr (t₀ + 1)) hG (hRun t₀); omega
  | succ n ih =>
    intro t₀ hLe
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, Nat.zero_le _, hG⟩
    · rcases ih (t₀ + 1)
          (Nat.le_of_lt_succ (Nat.lt_of_lt_of_le (hDec _ _ hG (hRun t₀)) hLe)) with
          ⟨k, hkLe, hkGoal⟩
      exact ⟨k + 1, Nat.succ_le_succ hkLe, by
        rw [show t₀ + (k + 1) = t₀ + 1 + k by omega]
        exact hkGoal⟩

theorem decreases_guarantees_eventually_bounded
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s) :
    ∃ t : Nat, t ≤ rank (tr 0) ∧ Goal (tr t) := by
  rcases decreases_bounded_from hRun hDec (rank (tr 0)) 0 (Nat.le_refl _) with ⟨k, hkLe, hkGoal⟩
  exact ⟨k, hkLe, by simpa using hkGoal⟩

theorem decreases_guarantees_eventually
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s) :
    Eventually Goal tr :=
  let ⟨t, _, hGoal⟩ := decreases_guarantees_eventually_bounded hRun hDec
  ⟨t, hGoal⟩

theorem wf_decreases_from
    {State α : Type} {R : α → α → Prop} {Next : State → State → Prop}
    {Goal : State → Prop} {measure : State → α} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → R (measure s') (measure s))
    {a : α} (hAcc : Acc R a) :
    ∀ t₀ : Nat, measure (tr t₀) = a → ∃ k : Nat, Goal (tr (t₀ + k)) := by
  induction hAcc with
  | intro _ _ ih =>
    intro t₀ hEq
    by_cases hG : Goal (tr t₀)
    · exact ⟨0, hG⟩
    · rcases ih _ (by rw [← hEq]; exact hDec _ _ hG (hRun t₀)) (t₀ + 1) rfl with ⟨k, hkGoal⟩
      exact ⟨k + 1, by rw [show t₀ + (k + 1) = t₀ + 1 + k by omega]; exact hkGoal⟩

theorem wf_decreases_guarantees_eventually
    {State α : Type} {R : α → α → Prop} {Next : State → State → Prop}
    {Goal : State → Prop} {measure : State → α} {tr : Trace State}
    (hWf : WellFounded R)
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → R (measure s') (measure s)) :
    Eventually Goal tr := by
  rcases wf_decreases_from hRun hDec (hWf.apply (measure (tr 0))) 0 rfl with ⟨k, hkGoal⟩
  exact ⟨k, by simpa using hkGoal⟩

/-! ## Section 4: Temporal `LeadsTo` (`~>`) Algebra -/

theorem leadsTo_refl
    {State : Type} {P : State → Prop} {tr : Trace State} :
    LeadsTo P P tr :=
  fun _ hPt => ⟨0, hPt⟩

theorem leadsTo_trans
    {State : Type} {P Q R : State → Prop} {tr : Trace State}
    (hPQ : LeadsTo P Q tr)
    (hQR : LeadsTo Q R tr) :
    LeadsTo P R tr := fun t hPt =>
  let ⟨k₁, hQ⟩ := hPQ t hPt
  let ⟨k₂, hR⟩ := hQR (t + k₁) hQ
  ⟨k₁ + k₂, by rw [← Nat.add_assoc]; exact hR⟩

theorem leadsTo_disj
    {State : Type} {P₁ P₂ Q : State → Prop} {tr : Trace State}
    (h₁ : LeadsTo P₁ Q tr)
    (h₂ : LeadsTo P₂ Q tr) :
    LeadsTo (fun s => P₁ s ∨ P₂ s) Q tr :=
  fun t hP => hP.elim (h₁ t) (h₂ t)

theorem leadsTo_implies_eventually
    {State : Type} {P Q : State → Prop} {tr : Trace State}
    (hInit : P (tr 0))
    (hLT : LeadsTo P Q tr) :
    Eventually Q tr :=
  let ⟨k, hkQ⟩ := hLT 0 hInit
  ⟨k, by simpa using hkQ⟩

theorem leadsTo_lattice
    {State α : Type} {R : α → α → Prop} {H : α → State → Prop} {Q : State → Prop}
    {tr : Trace State}
    (hWf : WellFounded R)
    (hStep : ∀ a, LeadsTo (H a) (fun s => Q s ∨ ∃ b, R b a ∧ H b s) tr) :
    LeadsTo (fun s => ∃ a, H a s) Q tr := by
  have hEach : ∀ a, LeadsTo (H a) Q tr := fun a => by
    induction (hWf.apply a) with
    | intro x _ ih =>
      intro t hHx
      rcases hStep x t hHx with ⟨k₁, hQ | ⟨b, hRbx, hHb⟩⟩
      · exact ⟨k₁, hQ⟩
      · rcases ih b hRbx (t + k₁) hHb with ⟨k₂, hQ2⟩
        exact ⟨k₁ + k₂, by rw [← Nat.add_assoc]; exact hQ2⟩
  exact fun t ⟨a, hHa⟩ => hEach a t hHa

/-! ## Section 5: Weak Fairness (`WeakFair`), Strong Fairness, and Lamport's `WF1` Rule -/

def WeakFair {State : Type} (_Next Act : State → State → Prop) (tr : Trace State) : Prop :=
  ∀ t : Nat, (∀ k : Nat, Enabled Act (tr (t + k))) → ∃ k : Nat, Act (tr (t + k)) (tr (t + k + 1))

def StrongFair {State : Type} (_Next Act : State → State → Prop) (tr : Trace State) : Prop :=
  InfinitelyOften (Enabled Act) tr →
    ∀ t : Nat, ∃ k : Nat, Act (tr (t + k)) (tr (t + k + 1))

theorem strongFair_implies_weakFair
    {State : Type} {Next Act : State → State → Prop} {tr : Trace State}
    (hSF : StrongFair Next Act tr) :
    WeakFair Next Act tr := by
  intro t hCont
  refine hSF (fun u => ?_) t
  by_cases hLe : t ≤ u
  · exact ⟨0, by simpa [Nat.add_sub_of_le hLe] using hCont (u - t)⟩
  · exact ⟨t - u, by simpa [Nat.add_sub_of_le (Nat.le_of_not_ge hLe)] using hCont 0⟩

private theorem persist_always
    {State : Type} {Next : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hPersist : ∀ s s', P s → ¬ Q s → Next s s' → P s' ∨ Q s')
    {t : Nat} (hPt : P (tr t)) (hNotQ : ∀ k : Nat, ¬ Q (tr (t + k))) :
    ∀ k : Nat, P (tr (t + k)) := by
  intro k; induction k with
  | zero => simpa using hPt
  | succ k ih =>
      exact (hPersist _ _ ih (hNotQ k) (hRun (t + k))).elim id
        fun hQ' => absurd hQ' (hNotQ (k + 1))

theorem wf1_liveness_rule
    {State : Type} {Next Act : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hPersist : ∀ s s', P s → ¬ Q s → Next s s' → P s' ∨ Q s')
    (hEnabled : ∀ s, P s → ¬ Q s → Enabled Act s)
    (hActGoal : ∀ s s', P s → ¬ Q s → Act s s' → Q s')
    (hWF : WeakFair Next Act tr) :
    LeadsTo P Q tr := by
  intro t hPt; apply Classical.byContradiction; intro hNoQ
  have hNotQ : ∀ k, ¬ Q (tr (t + k)) := fun k hQ => hNoQ ⟨k, hQ⟩
  have hAlwaysP := persist_always hRun hPersist hPt hNotQ
  rcases hWF t (fun k => hEnabled _ (hAlwaysP k) (hNotQ k)) with ⟨k, hAct⟩
  exact hNotQ (k + 1) (hActGoal _ _ (hAlwaysP k) (hNotQ k) hAct)

theorem sf1_liveness_rule
    {State : Type} {Next Act : State → State → Prop} {P Q : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hPersist : ∀ s s', P s → ¬ Q s → Next s s' → P s' ∨ Q s')
    (hShiftEnabled : ∀ t,
      (∀ k, P (tr (t + k)) ∧ ¬ Q (tr (t + k))) → InfinitelyOften (Enabled Act) tr)
    (hActGoal : ∀ s s', P s → ¬ Q s → Act s s' → Q s')
    (hSF : StrongFair Next Act tr) :
    LeadsTo P Q tr := by
  intro t hPt; apply Classical.byContradiction; intro hNoQ
  have hNotQ : ∀ k, ¬ Q (tr (t + k)) := fun k hQ => hNoQ ⟨k, hQ⟩
  have hAlwaysP := persist_always hRun hPersist hPt hNotQ
  rcases hSF (hShiftEnabled t fun k => ⟨hAlwaysP k, hNotQ k⟩) t with ⟨k, hAct⟩
  exact hNotQ (k + 1) (hActGoal _ _ (hAlwaysP k) (hNotQ k) hAct)

/-! ## Section 6: Safety + Liveness Persistence -/

theorem safety_plus_liveness_persistence
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hAbsorb : ∀ s s', Goal s → Next s s' → Goal s')
    (hEv : Eventually Goal tr) :
    EventuallyAlways Goal tr := by
  rcases hEv with ⟨t₀, hGoal0⟩
  have hFrom : ∀ k, Goal (tr (t₀ + k)) := fun k => by
    induction k with
    | zero => simpa using hGoal0
    | succ k ih => exact hAbsorb _ _ ih (hRun (t₀ + k))
  exact ⟨t₀, fun t hLe => by rw [← Nat.add_sub_of_le hLe]; exact hFrom (t - t₀)⟩

theorem decreases_plus_absorbing_persistence
    {State : Type} {Next : State → State → Prop} {Goal : State → Prop}
    {rank : State → Nat} {tr : Trace State}
    (hRun : IsRun Next tr)
    (hDec : ∀ s s', ¬ Goal s → Next s s' → rank s' < rank s)
    (hAbsorb : ∀ s s', Goal s → Next s s' → Goal s') :
    EventuallyAlways Goal tr :=
  safety_plus_liveness_persistence hRun hAbsorb (decreases_guarantees_eventually hRun hDec)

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

def CountdownNext (s s' : Nat) : Prop :=
  (s = 0 ∧ s' = 0) ∨ (s > 0 ∧ s' = s - 1)

def CountdownGoal (s : Nat) : Prop := s = 0

theorem countdown_terminates_and_persists
    {tr : Trace Nat} (hRun : IsRun CountdownNext tr) :
    (∃ t : Nat, t ≤ tr 0 ∧ CountdownGoal (tr t)) ∧
    EventuallyAlways CountdownGoal tr := by
  have hDec : ∀ s s', ¬ CountdownGoal s → CountdownNext s s' → s' < s := by
    intro s s' hNZ hS; simp only [CountdownGoal, CountdownNext] at hNZ hS; omega
  have hAbsorb : ∀ s s', CountdownGoal s → CountdownNext s s' → CountdownGoal s' := by
    intro s s' hZ hS; simp only [CountdownGoal, CountdownNext] at hZ hS ⊢; omega
  exact ⟨decreases_guarantees_eventually_bounded hRun hDec,
    decreases_plus_absorbing_persistence hRun hDec hAbsorb⟩

inductive OutboxState where
  | pending | retrying | delivered
  deriving DecidableEq, Repr

def DeliverAct (s s' : OutboxState) : Prop :=
  (s = .pending ∨ s = .retrying) ∧ s' = .delivered

def OutboxNext (s s' : OutboxState) : Prop :=
  (s = .pending ∧ (s' = .pending ∨ s' = .retrying ∨ s' = .delivered)) ∨
  (s = .retrying ∧ (s' = .retrying ∨ s' = .delivered)) ∨
  (s = .delivered ∧ s' = .delivered)

def InFlight (s : OutboxState) : Prop := s = .pending ∨ s = .retrying
def IsDelivered (s : OutboxState) : Prop := s = .delivered

theorem outbox_wf_leadsTo_delivered
    {tr : Trace OutboxState}
    (hRun : IsRun OutboxNext tr)
    (hWF : WeakFair OutboxNext DeliverAct tr) :
    LeadsTo InFlight IsDelivered tr := by
  refine wf1_liveness_rule (Next := OutboxNext) (Act := DeliverAct) hRun ?_
    (fun _ hIn _ => ⟨.delivered, hIn, rfl⟩) (fun _ _ _ _ hAct => hAct.2) hWF
  intro s s' hIn _ hNext
  rcases hNext with ⟨_, rfl | rfl | rfl⟩ | ⟨_, rfl | rfl⟩ | ⟨rfl, _⟩
  · exact .inl (.inl rfl)
  · exact .inl (.inr rfl)
  · exact .inr rfl
  · exact .inl (.inr rfl)
  · exact .inr rfl
  · rcases hIn with h | h <;> cases h

theorem outbox_eventually_always_delivered
    {tr : Trace OutboxState}
    (hRun : IsRun OutboxNext tr)
    (hInit : tr 0 = .pending)
    (hWF : WeakFair OutboxNext DeliverAct tr) :
    EventuallyAlways IsDelivered tr := by
  refine leadsTo_plus_absorbing_persistence hRun (.inl hInit)
    (outbox_wf_leadsTo_delivered hRun hWF) ?_
  intro _ _ hDel hNext
  rcases hNext with ⟨h, _⟩ | ⟨h, _⟩ | ⟨_, hDel'⟩
  · rw [hDel] at h; cases h
  · rw [hDel] at h; cases h
  · exact hDel'

end Examples

end Gift26
