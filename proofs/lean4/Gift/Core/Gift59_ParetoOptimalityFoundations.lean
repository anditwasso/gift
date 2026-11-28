-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Axiomatized design-space partial-order model over explicit lower-bound predicates; not an empirical benchmark or mechanized proof of the Rust compiler.
-- @spec(SPEC-M8) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! Gift59: Multi-Objective Pareto Optimality & Universal Infinite-Space Global Frontier
    (O1..O8, ADR-067 P-1 Zero-Overload 22-Keyword Knee, Laws #1..#5, and Lexicographic Pareto). -/

namespace Gift.Pareto

/-! ## 1. Core Multi-Objective Pareto Dominance & Partial Order Theory -/

def ParetoDominates {n : Nat} (u v : Fin n → Nat) : Prop :=
  (∀ i : Fin n, v i ≤ u i) ∧ (∃ j : Fin n, v j < u j)

def IsParetoOptimal {α : Type} {n : Nat}
    (score : α → Fin n → Nat) (space : List α) (x : α) : Prop :=
  x ∈ space ∧ ∀ y : α, y ∈ space → ¬ ParetoDominates (score y) (score x)

theorem pareto_irrefl {n : Nat} (u : Fin n → Nat) : ¬ ParetoDominates u u :=
  fun ⟨_, j, hj⟩ => Nat.lt_irrefl (u j) hj

theorem pareto_asymm {n : Nat} {u v : Fin n → Nat} (huv : ParetoDominates u v) : ¬ ParetoDominates v u :=
  fun ⟨hvu_le, _⟩ => let ⟨_, j, hj⟩ := huv; Nat.lt_irrefl (v j) (Nat.lt_of_lt_of_le hj (hvu_le j))

theorem pareto_trans {n : Nat} {u v w : Fin n → Nat}
    (huv : ParetoDominates u v) (hvw : ParetoDominates v w) : ParetoDominates u w :=
  ⟨fun i => Nat.le_trans (hvw.1 i) (huv.1 i),
   let ⟨j, hj⟩ := huv.2; ⟨j, Nat.lt_of_le_of_lt (hvw.1 j) hj⟩⟩

/-! ## 2. Strictly Positive Weighted-Sum Scalarization -/

def weightedSum : {n : Nat} → (Fin n → Nat) → (Fin n → Nat) → Nat
  | 0, _, _ => 0
  | n + 1, w, u =>
    w ⟨n, Nat.lt_succ_self n⟩ * u ⟨n, Nat.lt_succ_self n⟩ +
      weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                  (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)

theorem weightedSum_le_of_le :
    ∀ {n : Nat} (w u v : Fin n → Nat), (∀ i : Fin n, v i ≤ u i) → weightedSum w v ≤ weightedSum w u
  | 0, _, _, _, _ => Nat.le_refl 0
  | n + 1, w, u, v, hle =>
    Nat.add_le_add
      (Nat.mul_le_mul_left (w ⟨n, Nat.lt_succ_self n⟩) (hle ⟨n, Nat.lt_succ_self n⟩))
      (weightedSum_le_of_le
        (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩))

theorem weightedSum_lt_of_dominates :
    ∀ {n : Nat} (w u v : Fin n → Nat),
      (∀ i : Fin n, 0 < w i) → ParetoDominates u v → weightedSum w v < weightedSum w u
  | 0, _, _, _, _, ⟨_, j, _⟩ => absurd j.isLt (Nat.not_lt_zero j.val)
  | n + 1, w, u, v, hw, ⟨hle, j, hj⟩ => by
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ j.isLt) with hlt | heq
    · exact Nat.add_lt_add_of_le_of_lt
        (Nat.mul_le_mul_left (w ⟨n, Nat.lt_succ_self n⟩) (hle ⟨n, Nat.lt_succ_self n⟩))
        (weightedSum_lt_of_dominates
          (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i => hw ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          ⟨fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩, ⟨⟨j.val, hlt⟩, hj⟩⟩)
    · have hj_eq : j = ⟨n, Nat.lt_succ_self n⟩ := Fin.ext heq
      rw [hj_eq] at hj
      exact Nat.add_lt_add_of_lt_of_le
        (Nat.mul_lt_mul_of_pos_left hj (hw ⟨n, Nat.lt_succ_self n⟩))
        (weightedSum_le_of_le
          (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩))

/-- Any maximizer of a strictly positive weighted-sum scalarization lies on the Pareto frontier. -/
theorem weighted_sum_maximizer_is_pareto_optimal {α : Type} {n : Nat}
    (score : α → Fin n → Nat) (space : List α) (w : Fin n → Nat) (x : α)
    (hx : x ∈ space) (hw : ∀ i : Fin n, 0 < w i)
    (hmax : ∀ y : α, y ∈ space → weightedSum w (score y) ≤ weightedSum w (score x)) :
    IsParetoOptimal score space x :=
  ⟨hx, fun y hy hdom => Nat.lt_irrefl _
    (Nat.lt_of_lt_of_le (weightedSum_lt_of_dominates w (score y) (score x) hw hdom) (hmax y hy))⟩

/-! ## 3. Universal Infinite-Space Language Design Model (O1..O8 + ADR-067 P-1) -/

structure PhysicalBounds where
  minLookahead          : Nat
  minLookahead_pos      : 1 ≤ minLookahead
  minGrammarMdl         : Nat
  minCorpusMdl          : Nat
  maxNecessaryIntent    : Nat
  minWall2Tcb           : Nat
  minWall2Tcb_pos       : 1 ≤ minWall2Tcb
  minOutcomeAlgebra     : Nat
  minOutcomeAlgebra_ge4 : 4 ≤ minOutcomeAlgebra

structure UniversalLangDesign where
  parseLookahead      : Nat
  ll1Conflicts        : Nat
  overloadCount       : Nat
  grammarMdl          : Nat
  corpusMdl           : Nat
  humanControlTax     : Nat
  intentCoverage      : Nat
  honestEscalation    : Bool
  outcomeAlgebraCard  : Nat
  distributedSound    : Bool
  gcPauseTax          : Nat
  deterministicExec   : Bool
  wall2TcbSize        : Nat
  tcbDecoupled        : Bool
  meetEvidenceLattice : Bool
  deriving DecidableEq, Repr

def UniversalLangDesign.totalMdl (L : UniversalLangDesign) : Nat := L.grammarMdl + L.corpusMdl
def UniversalLangDesign.zeroCrossDomainOverload (L : UniversalLangDesign) : Prop := L.overloadCount = 0
abbrev zeroCrossDomainOverload := UniversalLangDesign.zeroCrossDomainOverload

def boolGe (a b : Bool) : Prop := b = true → a = true
def boolGt (a b : Bool) : Prop := a = true ∧ b = false

/-! ## 4. The Five Physical & Mathematical Feasibility Laws -/

def Law1_Undecidability (_B : PhysicalBounds) (L : UniversalLangDesign) : Prop :=
  L.honestEscalation = true

def Law2_MDL_And_LL1 (B : PhysicalBounds) (L : UniversalLangDesign) : Prop :=
  B.minLookahead ≤ L.parseLookahead ∧ B.minGrammarMdl + B.minCorpusMdl ≤ L.totalMdl

def Law3_TCB_Decoupling (B : PhysicalBounds) (L : UniversalLangDesign) : Prop :=
  B.minWall2Tcb ≤ L.wall2TcbSize ∧ L.tcbDecoupled = true ∧ L.meetEvidenceLattice = true

def Law4_SelectiveControl_Memory (B : PhysicalBounds) (L : UniversalLangDesign) : Prop :=
  L.intentCoverage ≤ B.maxNecessaryIntent ∧ L.deterministicExec = true

def Law5_Distributed_CAP_FLP_BFT (B : PhysicalBounds) (L : UniversalLangDesign) : Prop :=
  B.minOutcomeAlgebra ≤ L.outcomeAlgebraCard ∧ L.distributedSound = true

structure FeasibleUniverse (B : PhysicalBounds) (L : UniversalLangDesign) : Prop where
  law1 : Law1_Undecidability B L
  law2 : Law2_MDL_And_LL1 B L
  law3 : Law3_TCB_Decoupling B L
  law4 : Law4_SelectiveControl_Memory B L
  law5 : Law5_Distributed_CAP_FLP_BFT B L

/-! ## 5. Universal 8-Objective + ADR-067 P-1 Dominance & Global Pareto Optimality -/

structure WeaklyDominates (L₁ L₂ : UniversalLangDesign) : Prop where
  o1_lookahead        : L₁.parseLookahead ≤ L₂.parseLookahead
  o1_conflicts        : L₁.ll1Conflicts ≤ L₂.ll1Conflicts
  o1_overload         : L₁.overloadCount ≤ L₂.overloadCount
  o2_mdl              : L₁.totalMdl ≤ L₂.totalMdl
  o3_controlTax       : L₁.humanControlTax ≤ L₂.humanControlTax
  o4_intentCoverage   : L₂.intentCoverage ≤ L₁.intentCoverage
  o5_honestEscalation : boolGe L₁.honestEscalation L₂.honestEscalation
  o6_distributedSound : boolGe L₁.distributedSound L₂.distributedSound
  o7_gcPauseTax       : L₁.gcPauseTax ≤ L₂.gcPauseTax
  o7_deterministic    : boolGe L₁.deterministicExec L₂.deterministicExec
  o8_wall2TcbSize     : L₁.wall2TcbSize ≤ L₂.wall2TcbSize
  o8_tcbDecoupled     : boolGe L₁.tcbDecoupled L₂.tcbDecoupled
  o8_evidenceLattice  : boolGe L₁.meetEvidenceLattice L₂.meetEvidenceLattice

def StrictlyBetterOnSomeObjective (L₁ L₂ : UniversalLangDesign) : Prop :=
  L₁.parseLookahead < L₂.parseLookahead ∨
  L₁.ll1Conflicts < L₂.ll1Conflicts ∨
  L₁.overloadCount < L₂.overloadCount ∨
  L₁.totalMdl < L₂.totalMdl ∨
  L₁.humanControlTax < L₂.humanControlTax ∨
  L₂.intentCoverage < L₁.intentCoverage ∨
  boolGt L₁.honestEscalation L₂.honestEscalation ∨
  boolGt L₁.distributedSound L₂.distributedSound ∨
  L₁.gcPauseTax < L₂.gcPauseTax ∨
  boolGt L₁.deterministicExec L₂.deterministicExec ∨
  L₁.wall2TcbSize < L₂.wall2TcbSize ∨
  boolGt L₁.tcbDecoupled L₂.tcbDecoupled ∨
  boolGt L₁.meetEvidenceLattice L₂.meetEvidenceLattice

def StrictlyDominates (L₁ L₂ : UniversalLangDesign) : Prop :=
  WeaklyDominates L₁ L₂ ∧ StrictlyBetterOnSomeObjective L₁ L₂

theorem strictlyDominates_irrefl (L : UniversalLangDesign) : ¬ StrictlyDominates L L := by
  intro ⟨_, hstrict⟩
  rcases hstrict with h | h | h | h | h | h | h | h | h | h | h | h | h
  · exact Nat.lt_irrefl _ h
  · exact Nat.lt_irrefl _ h
  · exact Nat.lt_irrefl _ h
  · exact Nat.lt_irrefl _ h
  · exact Nat.lt_irrefl _ h
  · exact Nat.lt_irrefl _ h
  · exact Bool.noConfusion (h.1.symm.trans h.2)
  · exact Bool.noConfusion (h.1.symm.trans h.2)
  · exact Nat.lt_irrefl _ h
  · exact Bool.noConfusion (h.1.symm.trans h.2)
  · exact Nat.lt_irrefl _ h
  · exact Bool.noConfusion (h.1.symm.trans h.2)
  · exact Bool.noConfusion (h.1.symm.trans h.2)

def UniversalParetoOptimal (B : PhysicalBounds) (G : UniversalLangDesign) : Prop :=
  FeasibleUniverse B G ∧ ∀ L : UniversalLangDesign, FeasibleUniverse B L → ¬ StrictlyDominates L G

/-! ## 6. Gift ADR-067 P-1 Zero-Overload 22-Keyword Knee + 2-Wall Universal Optimality -/

def giftOptimal (B : PhysicalBounds) : UniversalLangDesign where
  parseLookahead      := B.minLookahead
  ll1Conflicts        := 0
  overloadCount       := 0
  grammarMdl          := B.minGrammarMdl
  corpusMdl           := B.minCorpusMdl
  humanControlTax     := 0
  intentCoverage      := B.maxNecessaryIntent
  honestEscalation    := true
  outcomeAlgebraCard  := B.minOutcomeAlgebra
  distributedSound    := true
  gcPauseTax          := 0
  deterministicExec   := true
  wall2TcbSize        := B.minWall2Tcb
  tcbDecoupled        := true
  meetEvidenceLattice := true

def giftSurgicalBounds (corpusMdl maxIntent wall2Tcb : Nat) (hTcb : 1 ≤ wall2Tcb) : PhysicalBounds where
  minLookahead          := 1
  minLookahead_pos      := Nat.le_refl 1
  minGrammarMdl         := 22
  minCorpusMdl          := corpusMdl
  maxNecessaryIntent    := maxIntent
  minWall2Tcb           := wall2Tcb
  minWall2Tcb_pos       := hTcb
  minOutcomeAlgebra     := 4
  minOutcomeAlgebra_ge4 := Nat.le_refl 4

theorem giftOptimal_universal_feasible (B : PhysicalBounds) : FeasibleUniverse B (giftOptimal B) where
  law1 := rfl
  law2 := ⟨Nat.le_refl _, Nat.le_refl _⟩
  law3 := ⟨Nat.le_refl _, rfl, rfl⟩
  law4 := ⟨Nat.le_refl _, rfl⟩
  law5 := ⟨Nat.le_refl _, rfl⟩

theorem giftOptimal_weakly_dominates_all_feasible
    (B : PhysicalBounds) (L : UniversalLangDesign) (hfeas : FeasibleUniverse B L) :
    WeaklyDominates (giftOptimal B) L where
  o1_lookahead        := hfeas.law2.1
  o1_conflicts        := Nat.zero_le _
  o1_overload         := Nat.zero_le _
  o2_mdl              := hfeas.law2.2
  o3_controlTax       := Nat.zero_le _
  o4_intentCoverage   := hfeas.law4.1
  o5_honestEscalation := fun _ => rfl
  o6_distributedSound := fun _ => rfl
  o7_gcPauseTax       := Nat.zero_le _
  o7_deterministic    := fun _ => rfl
  o8_wall2TcbSize     := hfeas.law3.1
  o8_tcbDecoupled     := fun _ => rfl
  o8_evidenceLattice  := fun _ => rfl

/-- No feasible language design `L` in the infinite design space strictly dominates `giftOptimal B`. -/
theorem giftOptimal_no_feasible_dominator
    (B : PhysicalBounds) (L : UniversalLangDesign) (hfeas : FeasibleUniverse B L) :
    ¬ StrictlyDominates L (giftOptimal B) := by
  intro ⟨_, hstrict⟩
  rcases hstrict with h | h | h | h | h | h | h | h | h | h | h | h | h
  · exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le h hfeas.law2.1)
  · exact Nat.not_lt_zero _ h
  · exact Nat.not_lt_zero _ h
  · exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le h hfeas.law2.2)
  · exact Nat.not_lt_zero _ h
  · exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le h hfeas.law4.1)
  · exact Bool.noConfusion h.2
  · exact Bool.noConfusion h.2
  · exact Nat.not_lt_zero _ h
  · exact Bool.noConfusion h.2
  · exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le h hfeas.law3.1)
  · exact Bool.noConfusion h.2
  · exact Bool.noConfusion h.2

/-- Universal infinite-space global Pareto optimality of `giftOptimal B`. -/
theorem giftOptimal_universal_pareto_optimal (B : PhysicalBounds) :
    UniversalParetoOptimal B (giftOptimal B) :=
  ⟨giftOptimal_universal_feasible B, giftOptimal_no_feasible_dominator B⟩

/-! ## 7. Structural Dominance over Overloaded 19-kw, Bloated 28-kw & Unfactored v2.4 Surfaces -/

/-- ADR-067 P-1 structural dominance over overloaded 19-keyword surfaces. -/
theorem giftOptimal_dominates_overloaded_19kw
    (B : PhysicalBounds) (L : UniversalLangDesign) (hfeas : FeasibleUniverse B L)
    (h22 : B.minGrammarMdl = 22) (h19 : L.grammarMdl ≤ 19) (hoverload : 1 ≤ L.overloadCount) :
    StrictlyDominates (giftOptimal B) L ∧ B.minCorpusMdl + 3 ≤ L.corpusMdl := by
  refine ⟨⟨giftOptimal_weakly_dominates_all_feasible B L hfeas,
           Or.inr (Or.inr (Or.inl (Nat.lt_of_lt_of_le (by decide : 0 < 1) hoverload)))⟩, ?_⟩
  have hmdl : B.minGrammarMdl + B.minCorpusMdl ≤ L.grammarMdl + L.corpusMdl := hfeas.law2.2
  rw [h22] at hmdl; omega

/-- Structural MDL dominance over bloated 28-keyword surfaces. -/
theorem giftOptimal_dominates_bloated_28kw
    (B : PhysicalBounds) (L : UniversalLangDesign) (hfeas : FeasibleUniverse B L)
    (h22 : B.minGrammarMdl = 22) (h28 : 28 ≤ L.grammarMdl) (hcorpus : B.minCorpusMdl ≤ L.corpusMdl) :
    StrictlyDominates (giftOptimal B) L := by
  refine ⟨giftOptimal_weakly_dominates_all_feasible B L hfeas, ?_⟩
  have hgram_lt : B.minGrammarMdl < L.grammarMdl := by rw [h22]; exact Nat.lt_of_lt_of_le (by decide : 22 < 28) h28
  exact Or.inr (Or.inr (Or.inr (Or.inl (Nat.add_lt_add_of_lt_of_le hgram_lt hcorpus))))

/-- Structural LL(1) dominance over unfactored 12-conflict legacy v2.4 surfaces. -/
theorem giftOptimal_dominates_unfactored_v24
    (B : PhysicalBounds) (L : UniversalLangDesign) (hfeas : FeasibleUniverse B L) (h12 : 12 ≤ L.ll1Conflicts) :
    StrictlyDominates (giftOptimal B) L :=
  ⟨giftOptimal_weakly_dominates_all_feasible B L hfeas,
   Or.inr (Or.inl (Nat.lt_of_lt_of_le (by decide : 0 < 12) h12))⟩

/-! ## 8. Lexicographic Pareto Unification & Amortized KL-vs-Structural Dominance -/

def LexDominates (B : PhysicalBounds) (L₁ L₂ : UniversalLangDesign) : Prop :=
  (FeasibleUniverse B L₁ ∧ ¬ FeasibleUniverse B L₂) ∨
  (FeasibleUniverse B L₁ ∧ FeasibleUniverse B L₂ ∧ StrictlyDominates L₁ L₂)

/-- Hard physical/mathematical ground is a priority-1 lexicographic Pareto objective. -/
theorem core_ground_is_lexicographic_pareto_special_case
    (B : PhysicalBounds) (g : UniversalLangDesign) (hopt : UniversalParetoOptimal B g) :
    ∀ L : UniversalLangDesign, ¬ LexDominates B L g := by
  intro L hlex
  rcases hopt with ⟨hg_feas, hg_undom⟩
  rcases hlex with ⟨_, hnot_feas⟩ | ⟨hL_feas, _, hdom⟩
  · exact hnot_feas hg_feas
  · exact hg_undom L hL_feas hdom

/-- Amortized one-time KL prior cost is strictly dominated by permanent structural gain at scale. -/
theorem amortized_kl_tax_dominated_by_permanent_structural_gain
    (klCost deltaTax : Nat) (hdelta : 1 ≤ deltaTax) :
    ∃ N0 : Nat, N0 = klCost ∧ ∀ N : Nat, N0 < N → klCost < N * deltaTax := by
  refine ⟨klCost, rfl, fun N hN => ?_⟩
  have hmul : N * 1 ≤ N * deltaTax := Nat.mul_le_mul_left N hdelta
  rw [Nat.mul_one] at hmul
  exact Nat.lt_of_lt_of_le hN hmul

/-- Intent-boundary decomposition: hard-intent feasibility + marginal Pareto non-domination yields unique lexicographic frontier. -/
theorem intent_boundary_decomposition_unique_frontier
    (B : PhysicalBounds) (g : UniversalLangDesign) (hopt : UniversalParetoOptimal B g) :
    FeasibleUniverse B g ∧
    (∀ L : UniversalLangDesign, FeasibleUniverse B L → ¬ StrictlyDominates L g) ∧
    (∀ L : UniversalLangDesign, ¬ FeasibleUniverse B L → LexDominates B g L) :=
  ⟨hopt.1, hopt.2, fun _ hL_infeas => Or.inl ⟨hopt.1, hL_infeas⟩⟩

/-- Equivalence of four-phase engineering closure and two-part lexicographic Pareto optimality. -/
theorem four_phase_reduces_to_two_part_lexicographic_pareto
    (B : PhysicalBounds) (g : UniversalLangDesign) :
    (FeasibleUniverse B g ∧
      (∀ L : UniversalLangDesign, FeasibleUniverse B L → ¬ StrictlyDominates L g) ∧
      (¬ (∃ L : UniversalLangDesign, LexDominates B L g))) ↔
    (UniversalParetoOptimal B g ∧
      ∀ L : UniversalLangDesign, ¬ LexDominates B L g) :=
  ⟨fun ⟨hg_feas, hg_undom, hno_ce⟩ => ⟨⟨hg_feas, hg_undom⟩, fun L hlex => hno_ce ⟨L, hlex⟩⟩,
   fun ⟨hopt, hlex_undom⟩ => ⟨hopt.1, hopt.2, fun ⟨L, hlex⟩ => hlex_undom L hlex⟩⟩

end Gift.Pareto
