-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! # Gift31: MARCO MUS/MSS Soundness & Counterexample Witness Refutation -/

namespace Gift31.MarcoMus

/-! ## Section 1: Core Semantic Framework -/

abbrev CSet (Constraint : Type) := List Constraint
abbrev Witness (Model : Type) := Model

def Subset {Constraint : Type} (S₁ S₂ : CSet Constraint) : Prop := ∀ c, c ∈ S₁ → c ∈ S₂
def StrictSubset {Constraint : Type} (S₁ S₂ : CSet Constraint) : Prop :=
  Subset S₁ S₂ ∧ ∃ c, c ∈ S₂ ∧ c ∉ S₁
def SatisfiesSet {Constraint Model : Type} (Sat : Model → Constraint → Prop) (M : Model)
    (S : CSet Constraint) : Prop := ∀ c ∈ S, Sat M c
def IsSat {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (S : CSet Constraint) : Prop :=
  ∃ M : Model, SatisfiesSet Sat M S
def IsUnsat {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (S : CSet Constraint) : Prop :=
  ¬ IsSat Sat S
def IsMus {Constraint Model : Type} [DecidableEq Constraint] (Sat : Model → Constraint → Prop)
    (S : CSet Constraint) : Prop := IsUnsat Sat S ∧ ∀ c ∈ S, IsSat Sat (S.erase c)
def IsMusStrict {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (S : CSet Constraint) : Prop :=
  IsUnsat Sat S ∧ ∀ T : CSet Constraint, StrictSubset T S → IsSat Sat T
def IsMss {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (U S : CSet Constraint) : Prop :=
  Subset S U ∧ IsSat Sat S ∧ ∀ c ∈ U, c ∉ S → IsUnsat Sat (c :: S)
def OracleSoundComplete {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (oracle : CSet Constraint → Bool) : Prop := ∀ S : CSet Constraint, oracle S = true ↔ IsSat Sat S
def refutesSpec {Constraint Model : Type} (Sat : Model → Constraint → Prop) (M : Witness Model)
    (spec : Constraint) : Prop := ¬ Sat M spec
def SemanticConsequence {Constraint Model : Type} (Sat : Model → Constraint → Prop)
    (premises : CSet Constraint) (spec : Constraint) : Prop :=
  ∀ M : Model, SatisfiesSet Sat M premises → Sat M spec

/-! ## Section 2: List & Subset Helper Lemmas -/

theorem subset_refl {Constraint : Type} (S : CSet Constraint) : Subset S S := fun _ h => h

private theorem subset_trans {Constraint : Type} {a b c : CSet Constraint}
    (h₁ : Subset a b) (h₂ : Subset b c) : Subset a c := fun x hx => h₂ x (h₁ x hx)

private theorem subset_cons_append {Constraint : Type} (c : Constraint) (a b : CSet Constraint) :
    Subset ((c :: a) ++ b) (a ++ c :: b) := fun _ hx => by
  simp only [List.cons_append, List.mem_cons, List.mem_append] at hx ⊢
  rcases hx with rfl | ha | hb
  · exact .inr (.inl rfl)
  · exact .inl ha
  · exact .inr (.inr hb)

private theorem subset_append_cons_right {Constraint : Type}
    (c : Constraint) (a b : CSet Constraint) :
    Subset (a ++ b) (a ++ c :: b) := fun _ hx => by
  simp only [List.mem_append] at hx ⊢
  exact hx.elim .inl fun hb => .inr (.tail c hb)

theorem mem_erase_of_ne {Constraint : Type} [DecidableEq Constraint]
    {a b : Constraint} {l : List Constraint} (hne : a ≠ b) (hmem : a ∈ l) : a ∈ l.erase b := by
  induction l with
  | nil => cases hmem
  | cons x _ ih =>
    simp only [List.erase_cons]
    by_cases hxb : (x == b) = true
    · simp only [hxb, ↓reduceIte]
      cases hmem with
      | head => exact absurd (eq_of_beq hxb) hne
      | tail _ h => exact h
    · simp only [hxb]
      cases hmem with
      | head => exact .head _
      | tail _ h => exact .tail _ (ih h)

theorem mem_of_mem_erase {Constraint : Type} [DecidableEq Constraint]
    {a b : Constraint} {l : List Constraint} (h : a ∈ l.erase b) : a ∈ l := by
  induction l with
  | nil => simp at h
  | cons x _ ih =>
    simp only [List.erase_cons] at h
    by_cases hxb : (x == b) = true
    · simp only [hxb, ↓reduceIte] at h; exact .tail _ h
    · simp only [hxb] at h
      cases h with
      | head => exact .head _
      | tail _ h' => exact .tail _ (ih h')

theorem erase_subset {Constraint : Type} [DecidableEq Constraint]
    (S : CSet Constraint) (c : Constraint) : Subset (S.erase c) S := fun _ h => mem_of_mem_erase h

theorem not_mem_erase_of_nodup {Constraint : Type} [DecidableEq Constraint]
    {c : Constraint} {l : List Constraint} (hnodup : l.Nodup) : c ∉ l.erase c := by
  induction l with
  | nil => simp
  | cons x _ ih =>
    rw [List.nodup_cons] at hnodup; rcases hnodup with ⟨hx, hxs⟩
    simp only [List.erase_cons]
    by_cases hxc : (x == c) = true
    · simp only [hxc, ↓reduceIte]; rw [← eq_of_beq hxc]; exact hx
    · simp only [hxc]; intro hmem
      cases hmem with
      | head => exact hxc (beq_self_eq_true c)
      | tail _ ht => exact ih hxs ht

theorem erase_cons_self {Constraint : Type} [DecidableEq Constraint]
    (c : Constraint) (l : List Constraint) : (c :: l).erase c = l := by simp

theorem erase_cons_of_ne {Constraint : Type} [DecidableEq Constraint]
    {c x : Constraint} (hne : c ≠ x) (l : List Constraint) : (c :: l).erase x = c :: l.erase x := by
  rw [List.erase_cons]; split
  · rename_i heq; exact absurd (eq_of_beq heq) hne
  · rfl

theorem mem_erase_of_dup {Constraint : Type} [DecidableEq Constraint]
    {c : Constraint} {l : List Constraint} (hc : c ∈ l) : c ∈ (c :: l).erase c := by
  rw [erase_cons_self]; exact hc

/-! ## Section 3: Monotonicity of UNSAT & Antitonicity of SAT -/

theorem sat_antitone {Constraint Model : Type} {Sat : Model → Constraint → Prop}
    {S₁ S₂ : CSet Constraint} (hsub : Subset S₁ S₂) (hsat : IsSat Sat S₂) : IsSat Sat S₁ :=
  let ⟨M, hM⟩ := hsat; ⟨M, fun c hc => hM c (hsub c hc)⟩

theorem unsat_monotone {Constraint Model : Type} {Sat : Model → Constraint → Prop}
    {S₁ S₂ : CSet Constraint} (hsub : Subset S₁ S₂) (hunsat : IsUnsat Sat S₁) : IsUnsat Sat S₂ :=
  fun hsat₂ => hunsat (sat_antitone hsub hsat₂)

/-! ## Section 4: MUS Structural Properties & Strict Minimality Equivalence -/

theorem mus_nodup {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint} (hmus : IsMus Sat S) : S.Nodup := by
  rcases hmus with ⟨hunsat, hmin⟩
  suffices ∀ l₁ l₂ : List Constraint, S = l₁ ++ l₂ → l₂.Nodup from this [] S rfl
  intro l₁ l₂ heq
  induction l₂ generalizing l₁ with
  | nil => exact List.nodup_nil
  | cons x xs ih =>
    rw [List.nodup_cons]
    refine ⟨fun hx_in_xs => ?_,
      ih (l₁ ++ [x]) (by rw [heq, List.append_assoc]; rfl)⟩
    have hx_in_S : x ∈ S := by rw [heq]; exact List.mem_append_right l₁ (.head xs)
    refine hunsat (sat_antitone (fun c hc => ?_) (hmin x hx_in_S))
    by_cases hcx : c = x
    · subst hcx; rw [heq]; clear heq hx_in_S hmin hunsat ih
      induction l₁ with
      | nil => exact mem_erase_of_dup hx_in_xs
      | cons y ys ihy =>
        simp only [List.cons_append, List.erase_cons]
        by_cases hyc : (y == c) = true
        · simp only [hyc, ↓reduceIte]; exact List.mem_append_right ys (.head xs)
        · simp only [hyc]; exact .tail y ihy
    · exact mem_erase_of_ne hcx hc

theorem isMus_implies_isMusStrict {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint} (hmus : IsMus Sat S) :
    IsMusStrict Sat S := by
  refine ⟨hmus.1, fun T ⟨hsub, c, hcS, hcNotT⟩ => ?_⟩
  have hsub_erase : Subset T (S.erase c) := fun x hxT =>
    mem_erase_of_ne (fun h => hcNotT (h ▸ hxT)) (hsub x hxT)
  exact sat_antitone hsub_erase (hmus.2 c hcS)

theorem isMusStrict_implies_isMus {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint}
    (hnodup : S.Nodup) (hstrict : IsMusStrict Sat S) : IsMus Sat S :=
  ⟨hstrict.1,
   fun c hcS =>
     hstrict.2 (S.erase c) ⟨erase_subset S c, c, hcS, not_mem_erase_of_nodup hnodup⟩⟩

/-! ## Section 5: MARCO Deletion-Based MUS Shrinker (`shrinkMus`) -/

def shrinkMusAux {Constraint : Type} (oracle : CSet Constraint → Bool)
    (kept : CSet Constraint) : CSet Constraint → CSet Constraint
  | [] => kept
  | c :: rest =>
      if oracle (kept ++ rest) then shrinkMusAux oracle (c :: kept) rest
      else shrinkMusAux oracle kept rest

def shrinkMus {Constraint : Type} (oracle : CSet Constraint → Bool) (S : CSet Constraint) :
    CSet Constraint := shrinkMusAux oracle [] S

theorem shrinkMusAux_subset {Constraint : Type} (oracle : CSet Constraint → Bool)
    (kept rem : CSet Constraint) : Subset (shrinkMusAux oracle kept rem) (kept ++ rem) := by
  induction rem generalizing kept with
  | nil => simp only [shrinkMusAux, List.append_nil]; exact subset_refl kept
  | cons c rest ih =>
    simp only [shrinkMusAux]; split
    · exact subset_trans (ih (c :: kept)) (subset_cons_append c kept rest)
    · exact subset_trans (ih kept) (subset_append_cons_right c kept rest)

theorem shrinkMus_subset {Constraint : Type}
    (oracle : CSet Constraint → Bool) (S : CSet Constraint) :
    Subset (shrinkMus oracle S) S := by
  simpa [shrinkMus] using shrinkMusAux_subset oracle [] S

private theorem shrinkMusAux_invariant {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle) (kept rem : CSet Constraint)
    (hunsat : IsUnsat Sat (kept ++ rem)) (hmin : ∀ x ∈ kept, IsSat Sat ((kept.erase x) ++ rem)) :
    IsMus Sat (shrinkMusAux oracle kept rem) := by
  induction rem generalizing kept with
  | nil =>
    simp only [shrinkMusAux]
    exact ⟨by simpa using hunsat, fun x hx => by simpa using hmin x hx⟩
  | cons c rest ih =>
    simp only [shrinkMusAux]
    by_cases htest : oracle (kept ++ rest) = true
    · simp only [htest, ↓reduceIte]
      have hsat_drop : IsSat Sat (kept ++ rest) := (horacle _).mp htest
      have hc_not_in_kept : c ∉ kept := fun hc => hunsat (sat_antitone (fun _ hx => by
        simp only [List.mem_append, List.mem_cons] at hx ⊢
        rcases hx with h | rfl | h
        · exact .inl h
        · exact .inl hc
        · exact .inr h) hsat_drop)
      refine ih (c :: kept) (unsat_monotone (fun _ hx => by
        simp only [List.cons_append, List.mem_append, List.mem_cons] at hx ⊢
        rcases hx with h | rfl | h
        · exact .inr (.inl h)
        · exact .inl rfl
        · exact .inr (.inr h)) hunsat) (fun x hx => ?_)
      cases hx with
      | head => rw [erase_cons_self]; exact hsat_drop
      | tail _ hx_kept =>
        have hne : c ≠ x := fun h => hc_not_in_kept (h ▸ hx_kept)
        rw [erase_cons_of_ne hne]
        exact sat_antitone (subset_cons_append c (kept.erase x) rest) (hmin x hx_kept)
    · simp only [htest]
      exact ih kept (fun hsat => htest ((horacle _).mpr hsat))
        (fun x hx => sat_antitone (subset_append_cons_right c (kept.erase x) rest) (hmin x hx))

theorem shrinkMus_is_mus {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle) {S : CSet Constraint} (hunsat : IsUnsat Sat S) :
    IsMus Sat (shrinkMus oracle S) ∧ Subset (shrinkMus oracle S) S :=
  ⟨shrinkMusAux_invariant horacle [] S (by simpa using hunsat) (fun _ hx => by cases hx),
   shrinkMus_subset oracle S⟩

/-! ## Section 6: MARCO Dual MSS Grower (`growMss`) & Map-Blocking Soundness -/

def growMssAux {Constraint : Type} (oracle : CSet Constraint → Bool)
    (acc : CSet Constraint) : CSet Constraint → CSet Constraint
  | [] => acc
  | c :: rest =>
      if oracle (c :: acc) then growMssAux oracle (c :: acc) rest
      else growMssAux oracle acc rest

def growMss {Constraint : Type} (oracle : CSet Constraint → Bool) (S U : CSet Constraint) :
    CSet Constraint := growMssAux oracle S U

theorem growMssAux_subset_acc {Constraint : Type} (oracle : CSet Constraint → Bool)
    (acc rem : CSet Constraint) : Subset acc (growMssAux oracle acc rem) := by
  induction rem generalizing acc with
  | nil => exact subset_refl acc
  | cons c _ ih =>
    simp only [growMssAux]; split
    · exact fun x hx => ih (c :: acc) x (.tail c hx)
    · exact ih acc

theorem growMssAux_subset_union {Constraint : Type} (oracle : CSet Constraint → Bool)
    (acc rem : CSet Constraint) : Subset (growMssAux oracle acc rem) (acc ++ rem) := by
  induction rem generalizing acc with
  | nil => simp only [growMssAux, List.append_nil]; exact subset_refl acc
  | cons c rest ih =>
    simp only [growMssAux]; split
    · exact subset_trans (ih (c :: acc)) (subset_cons_append c acc rest)
    · exact subset_trans (ih acc) (subset_append_cons_right c acc rest)

private theorem growMssAux_invariant {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle) (acc rem : CSet Constraint) (hsat : IsSat Sat acc) :
    IsSat Sat (growMssAux oracle acc rem) ∧
    ∀ c ∈ rem, c ∉ growMssAux oracle acc rem → IsUnsat Sat (c :: growMssAux oracle acc rem) := by
  induction rem generalizing acc with
  | nil => exact ⟨hsat, fun _ h => by cases h⟩
  | cons c rest ih =>
    simp only [growMssAux]
    by_cases htest : oracle (c :: acc) = true
    · simp only [htest, ↓reduceIte]
      rcases ih (c :: acc) ((horacle _).mp htest) with ⟨hsat_res, hmax_rest⟩
      refine ⟨hsat_res, fun x hx hx_not => ?_⟩
      cases hx with
      | head => exact absurd (growMssAux_subset_acc oracle (c :: acc) rest c (.head acc)) hx_not
      | tail _ hx_rest => exact hmax_rest x hx_rest hx_not
    · simp only [htest]
      rcases ih acc hsat with ⟨hsat_res, hmax_rest⟩
      refine ⟨hsat_res, fun x hx hx_not => ?_⟩
      cases hx with
      | head =>
        refine unsat_monotone (fun y hy => ?_) (fun h => htest ((horacle _).mpr h))
        cases hy with
        | head => exact .head _
        | tail _ hy_acc => exact .tail c (growMssAux_subset_acc oracle acc rest y hy_acc)
      | tail _ hx_rest => exact hmax_rest x hx_rest hx_not

theorem growMss_is_mss {Constraint Model : Type} {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool} (horacle : OracleSoundComplete Sat oracle)
    {S U : CSet Constraint} (hsub : Subset S U) (hsat : IsSat Sat S) :
    IsMss Sat U (growMss oracle S U) ∧ Subset S (growMss oracle S U) := by
  rcases growMssAux_invariant horacle S U hsat with ⟨hsat_res, hmax⟩
  exact ⟨⟨fun x hx =>
      (List.mem_append.mp (growMssAux_subset_union oracle S U x hx)).elim (hsub x) id,
    hsat_res, hmax⟩, growMssAux_subset_acc oracle S U⟩

theorem marco_block_up_sound {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {U S : CSet Constraint}
    (hunsat : IsUnsat Sat U) (hstrict : StrictSubset U S) : IsUnsat Sat S ∧ ¬ IsMus Sat S :=
  ⟨unsat_monotone hstrict.1 hunsat,
   fun hmus => hunsat ((isMus_implies_isMusStrict hmus).2 U hstrict)⟩

theorem marco_block_down_sound {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {M S : CSet Constraint}
    (hsat : IsSat Sat M) (hsub : Subset S M) : IsSat Sat S ∧ ¬ IsMus Sat S :=
  let hsatS := sat_antitone hsub hsat; ⟨hsatS, fun hmus => hmus.1 hsatS⟩

/-! ## Section 7: Counterexample Witness Refutation & MUS Explanation Soundness -/

theorem counterexample_witness_sound {Constraint Model : Type} {Sat : Model → Constraint → Prop}
    {premises : CSet Constraint} {spec : Constraint} {M : Witness Model}
    (hprem : SatisfiesSet Sat M premises) (hrefute : refutesSpec Sat M spec) :
    ¬ SemanticConsequence Sat premises spec := fun hcons => hrefute (hcons M hprem)

theorem not_consequence_iff_exists_witness {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {premises : CSet Constraint} {spec : Constraint} :
    (¬ SemanticConsequence Sat premises spec) ↔
    (∃ M : Witness Model, SatisfiesSet Sat M premises ∧ refutesSpec Sat M spec) :=
  ⟨fun hnot => Classical.byContradiction fun hno =>
     hnot fun M hM => Classical.byContradiction fun hnspec => hno ⟨M, hM, hnspec⟩,
   fun ⟨_, hM, href⟩ => counterexample_witness_sound hM href⟩

theorem unsat_refutation_implies_consequence {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {premises : CSet Constraint} {spec negSpec : Constraint}
    (hneg : ∀ M : Model, Sat M negSpec ↔ ¬ Sat M spec)
    (hunsat : IsUnsat Sat (negSpec :: premises)) :
    SemanticConsequence Sat premises spec := fun M hM =>
  Classical.byContradiction fun hnspec =>
    hunsat ⟨M, fun c hc => by
      cases hc with
      | head => exact (hneg M).mpr hnspec
      | tail _ hcp => exact hM c hcp⟩

theorem mus_explains_consequence {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {premises : CSet Constraint} {spec negSpec : Constraint}
    {U : CSet Constraint} (hneg : ∀ M : Model, Sat M negSpec ↔ ¬ Sat M spec)
    (hmus : IsMus Sat U) (hsub : Subset U (negSpec :: premises)) :
    (negSpec ∈ U →
      SemanticConsequence Sat (U.erase negSpec) spec ∧
      ∀ p ∈ U.erase negSpec, ¬ SemanticConsequence Sat ((U.erase negSpec).erase p) spec) ∧
    (negSpec ∉ U → Subset U premises ∧ IsUnsat Sat U) := by
  refine ⟨fun hneg_in => ?_, fun hneg_not_in => ⟨fun c hc => ?_, hmus.1⟩⟩
  · refine ⟨unsat_refutation_implies_consequence hneg
        (unsat_monotone (fun c hc => ?_) hmus.1),
      fun p hp_in => ?_⟩
    · by_cases hcn : c = negSpec
      · subst hcn; exact .head _
      · exact .tail _ (mem_erase_of_ne hcn hc)
    · have hp_ne : p ≠ negSpec := fun heq => not_mem_erase_of_nodup (mus_nodup hmus) (heq ▸ hp_in)
      rcases hmus.2 p (mem_of_mem_erase hp_in) with ⟨M, hM⟩
      exact counterexample_witness_sound
        (fun c hc => hM c (mem_erase_of_ne
          (fun heq => not_mem_erase_of_nodup (List.Nodup.erase negSpec (mus_nodup hmus)) (heq ▸ hc))
          (mem_of_mem_erase (mem_of_mem_erase hc))))
        ((hneg M).mp (hM negSpec (mem_erase_of_ne hp_ne.symm hneg_in)))
  · cases hsub c hc with
    | head => exact absurd hc hneg_not_in
    | tail _ hcp => exact hcp

end Gift31.MarcoMus
